//! Saved settings of Desktop Studio, and the files made from them.
//!
//! Every change is stored in ~/.config/niri-arch/studio.json. From it this module writes
//! small override files next to the shipped configs, which it never edits:
//!   niri/studio.kdl  waybar/studio.jsonc  waybar/studio.css  rofi/studio.rasi
//!   swayidle/config  niri-arch/studio.env  kitty/studio.conf
use crate::compositor;
use crate::system::{self, config_dir, quiet, root, run, start, state_dir, uid};
use crate::Res;
use regex_lite::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Bool,
    Int(i64, i64),
    Text,
    Font,
    Cursor,
    Choice(&'static [&'static str]),
    /// A file in waybar/styles
    Style,
}
use Kind::*;

pub struct Setting {
    pub page: &'static str,
    pub group: &'static str,
    pub key: &'static str,
    pub kind: Kind,
    pub default: &'static str,
    pub label: &'static str,
    pub help: &'static str,
}
const fn s(page: &'static str, group: &'static str, key: &'static str, kind: Kind, default: &'static str, label: &'static str, help: &'static str) -> Setting {
    Setting { page, group, key, kind, default, label, help }
}

pub static SCHEMA: &[Setting] = &[
    s("Windows", "Layout", "gaps", Int(0, 80), "12", "Gap between windows", "In pixels."),
    s("Windows", "Layout", "column_width", Choice(&["one third", "half", "two thirds", "full"]), "half", "Width of new windows", ""),
    s("Windows", "Layout", "center", Choice(&["never", "when it doesn't fit", "always"]), "when it doesn't fit", "Center the focused column", ""),
    s("Windows", "Layout", "center_single", Bool, "true", "Center a window that is alone", ""),
    s("Windows", "Layout", "preset_widths", Text, "33.333, 50, 66.667, 100", "Widths to cycle through (%)", "Mod+R goes through them."),
    s("Windows", "Layout", "preset_heights", Text, "33.333, 50, 66.667", "Heights to cycle through (%)", "Mod+Ctrl+Shift+R goes through them."),
    s("Windows", "Layout", "new_tabbed", Bool, "false", "Start new columns with tabs", "Mod+W switches a column."),
    s("Windows", "Layout", "insert_hint", Bool, "true", "Show where a dragged window will land", ""),
    s("Windows", "Layout", "hint_color", Text, "", "Color of that hint", ""),
    s("Windows", "Layout", "strut_left", Int(-500, 1000), "0", "Free space on the left", "In pixels, on top of the gaps. The neighboring columns peek in there."),
    s("Windows", "Layout", "strut_right", Int(-500, 1000), "0", "Free space on the right", ""),
    s("Windows", "Layout", "strut_top", Int(-500, 1000), "0", "Free space at the top", ""),
    s("Windows", "Layout", "strut_bottom", Int(-500, 1000), "0", "Free space at the bottom", ""),
    s("Windows", "Layout", "no_csd", Bool, "true", "Hide title bars", "Apps pick this up when they are reopened."),
    s("Windows", "Look", "radius", Int(0, 40), "14", "Corner radius", ""),
    s("Windows", "Look", "ring", Int(0, 12), "2", "Focus outline width", "0 turns the outline off."),
    s("Windows", "Look", "ring_color", Text, "", "Color of the focus outline", "Like #cba6f7. Empty uses the theme."),
    s("Windows", "Look", "ring_idle", Text, "", "Color of the other outlines", "Empty uses the theme."),
    s("Windows", "Look", "ring2_color", Text, "", "Second color of the focus outline", "Makes a gradient with the first."),
    s("Windows", "Look", "idle2_color", Text, "", "Second color of the other outlines", ""),
    s("Windows", "Look", "ring_angle", Int(-360, 360), "45", "Angle of the gradient", "In degrees."),
    s("Windows", "Look", "ring_span", Choice(&["all windows together", "each window"]), "all windows together", "Spread the gradient over", ""),
    s("Windows", "Look", "ring_blend", Choice(&["srgb", "srgb-linear", "oklab", "oklch shorter hue", "oklch longer hue", "oklch increasing hue", "oklch decreasing hue"]), "srgb", "Mix the colors in", "oklab looks most even. oklch longer hue goes through the rainbow."),
    s("Windows", "Look", "border", Int(0, 20), "0", "Border width", "A border takes space inside the window, the outline doesn't. 0 turns it off."),
    s("Windows", "Look", "inactive_opacity", Int(30, 100), "100", "Opacity of unfocused windows (%)", ""),
    s("Windows", "Shadows", "shadow", Bool, "true", "Shadows", ""),
    s("Windows", "Shadows", "shadow_soft", Int(0, 200), "28", "Shadow softness", ""),
    s("Windows", "Shadows", "shadow_spread", Int(-50, 200), "4", "Shadow size", ""),
    s("Windows", "Shadows", "shadow_x", Int(-100, 100), "0", "Shadow shift to the right", ""),
    s("Windows", "Shadows", "shadow_y", Int(-100, 100), "6", "Shadow shift down", ""),
    s("Windows", "Shadows", "shadow_dark", Int(0, 100), "44", "Shadow darkness (%)", ""),
    s("Windows", "Shadows", "shadow_behind", Bool, "false", "Draw the shadow behind the window too", "Only shows through see-through windows."),
    s("Windows", "Tab bar", "tabs_on", Bool, "true", "Show the tab bar", "For columns with tabs (Mod+W)."),
    s("Windows", "Tab bar", "tabs_side", Choice(&["left", "right", "top", "bottom"]), "top", "Side of the tab bar", ""),
    s("Windows", "Tab bar", "tabs_single", Bool, "true", "Hide it for a single tab", ""),
    s("Windows", "Tab bar", "tabs_inside", Bool, "true", "Keep it inside the column", "The windows get a bit smaller."),
    s("Windows", "Tab bar", "tabs_color", Text, "", "Color of the open tab", ""),
    s("Windows", "Tab bar", "tabs_idle_color", Text, "", "Color of the other tabs", ""),
    s("Windows", "Tab bar", "tabs_width", Int(1, 40), "4", "Tab bar thickness", ""),
    s("Windows", "Tab bar", "tabs_length", Int(5, 100), "40", "Tab bar length (%)", ""),
    s("Windows", "Tab bar", "tabs_gap", Int(-50, 50), "6", "Distance from the window", ""),
    s("Windows", "Tab bar", "tabs_between", Int(0, 50), "4", "Gap between tabs", ""),
    s("Windows", "Tab bar", "tabs_radius", Int(0, 40), "4", "Tab corner radius", ""),
    s("Workspaces", "Workspaces", "ws_back", Bool, "true", "Same shortcut again goes back", "Pressing Mod+2 on workspace 2 returns to the one before."),
    s("Workspaces", "Workspaces", "ws_empty_top", Bool, "false", "Keep an empty workspace above the first", ""),
    s("Overview", "Overview", "overview_zoom", Int(10, 75), "50", "Workspace size in the overview (%)", ""),
    s("Overview", "Overview", "ov_shadow", Bool, "false", "Shadows behind the workspaces", ""),
    s("Overview", "Behind the workspaces", "ov_wall", Choice(&["blurred wallpaper", "sharp wallpaper", "one color"]), "blurred wallpaper", "Show", "Also seen while switching workspaces."),
    s("Overview", "Behind the workspaces", "ov_blur", Int(1, 100), "18", "Blur in the overview", "Higher is softer."),
    s("Overview", "Behind the workspaces", "ov_dim", Int(0, 90), "25", "Darken it (%)", ""),
    s("Overview", "Behind the workspaces", "ov_color", Text, "", "The one color", "Like #1e1e2e. Empty uses the theme."),
    s("Overview", "Corners that open it", "hot_corner", Bool, "true", "Top left", ""),
    s("Overview", "Corners that open it", "hot_tr", Bool, "false", "Top right", ""),
    s("Overview", "Corners that open it", "hot_bl", Bool, "false", "Bottom left", ""),
    s("Overview", "Corners that open it", "hot_br", Bool, "false", "Bottom right", ""),
    s("Overview", "Window switcher (Alt+Tab)", "alt_on", Bool, "true", "Use the window switcher", ""),
    s("Overview", "Window switcher (Alt+Tab)", "alt_delay", Int(0, 2000), "150", "Show it after (ms)", "A quick Alt+Tab switches without showing it."),
    s("Overview", "Window switcher (Alt+Tab)", "alt_height", Int(50, 2000), "420", "Largest preview height", ""),
    s("Overview", "Window switcher (Alt+Tab)", "alt_scale", Int(5, 100), "50", "Largest preview size (%)", "Compared to the real window."),
    s("Overview", "Window switcher (Alt+Tab)", "alt_padding", Int(0, 100), "18", "Space around the chosen window", ""),
    s("Overview", "Window switcher (Alt+Tab)", "alt_radius", Int(0, 60), "16", "Highlight corner radius", ""),
    s("Overview", "Dragging to the screen edge", "drag_edge", Int(0, 500), "30", "Width of the edge", "Dragging a window there scrolls. 0 turns it off."),
    s("Overview", "Dragging to the screen edge", "drag_delay", Int(0, 3000), "100", "Wait before scrolling (ms)", ""),
    s("Overview", "Dragging to the screen edge", "drag_speed", Int(1, 10000), "1500", "Scroll speed", "In pixels a second."),
    s("Effects", "Blur", "blur", Bool, "true", "Blur behind the bar, menus and terminal", "Turn this off if animations stutter."),
    s("Effects", "Blur", "blur_passes", Int(1, 6), "3", "Blur strength", "Higher is smoother and costs more graphics power."),
    s("Effects", "Blur", "blur_offset", Int(0, 200), "35", "Blur spread", "Too high for the strength shows a pattern."),
    s("Effects", "Blur", "blur_noise", Int(0, 50), "2", "Grain (%)", "Hides stripes in smooth colors."),
    s("Effects", "Blur", "blur_color", Int(0, 400), "140", "Color strength behind the blur (%)", "100 leaves the colors alone."),
    s("Effects", "Blur", "blur_terminals", Bool, "true", "Blur behind terminals", "Only shows while the terminal is see-through."),
    s("Effects", "Motion", "animations", Bool, "true", "Animations", ""),
    s("Effects", "Motion", "speed", Int(25, 400), "100", "Animation speed (%)", "200 is twice as fast."),
    s("Effects", "Motion", "anim_feel", Choice(&["smooth", "crisp", "bouncy", "calm"]), "smooth", "Feel", ""),
    s("Effects", "Animate", "anim_workspace", Bool, "true", "Switching workspaces", ""),
    s("Effects", "Animate", "anim_open", Bool, "true", "Opening windows", ""),
    s("Effects", "Animate", "anim_close", Bool, "true", "Closing windows", ""),
    s("Effects", "Animate", "anim_scroll", Bool, "true", "Scrolling between columns", ""),
    s("Effects", "Animate", "anim_move", Bool, "true", "Moving windows", ""),
    s("Effects", "Animate", "anim_resize", Bool, "true", "Resizing windows", ""),
    s("Effects", "Animate", "anim_overview", Bool, "true", "The overview", ""),
    s("Effects", "Animate", "anim_switcher", Bool, "true", "Closing the window switcher", ""),
    s("Effects", "Animate", "anim_shot", Bool, "true", "Opening the screenshot tool", ""),
    s("Effects", "Animate", "anim_notice", Bool, "true", "niri's own messages", ""),
    s("Effects", "Windows open and close", "anim_open_look", Choice(&["fade and grow", "rise", "dissolve", "unroll", "own file"]), "fade and grow", "Opening", ""),
    s("Effects", "Windows open and close", "anim_open_ms", Int(10, 3000), "180", "Opening takes (ms)", ""),
    s("Effects", "Windows open and close", "anim_open_curve", Choice(&["linear", "ease-out-quad", "ease-out-cubic", "ease-out-expo"]), "ease-out-expo", "Pace of opening", ""),
    s("Effects", "Windows open and close", "anim_open_file", Text, "", "Own shader for opening", "A GLSL file with a function open_color."),
    s("Effects", "Windows open and close", "anim_close_look", Choice(&["fade and shrink", "fall", "dissolve", "roll up", "own file"]), "fade and shrink", "Closing", ""),
    s("Effects", "Windows open and close", "anim_close_ms", Int(10, 3000), "140", "Closing takes (ms)", ""),
    s("Effects", "Windows open and close", "anim_close_curve", Choice(&["linear", "ease-out-quad", "ease-out-cubic", "ease-out-expo"]), "ease-out-quad", "Pace of closing", ""),
    s("Effects", "Windows open and close", "anim_close_file", Text, "", "Own shader for closing", "A GLSL file with a function close_color."),
    s("Effects", "Windows open and close", "anim_resize_look", Choice(&["stretch", "own file"]), "stretch", "Changing size", ""),
    s("Effects", "Windows open and close", "anim_resize_file", Text, "", "Own shader for changing size", "A GLSL file with a function resize_color."),
    s("Keyboard", "Layout", "layouts", Text, "", "Layouts", "Codes separated by commas, for example us,in. Empty uses the system layout. Mod+Alt+Space switches."),
    s("Keyboard", "Layout", "variants", Text, "", "Layout variants", "One per layout, separated by commas. For example “,hin-wx”."),
    s("Keyboard", "Layout", "xkb_options", Text, "", "Keyboard options", "For example caps:escape."),
    s("Keyboard", "Layout", "kb_model", Text, "", "Keyboard model", "Only for unusual keyboards, for example macbook79."),
    s("Keyboard", "Layout", "kb_file", Text, "", "Own XKB file", "A full path to a keymap. It replaces the settings above."),
    s("Keyboard", "Layout", "kb_track", Choice(&["everywhere", "each window"]), "everywhere", "Remember the layout for", ""),
    s("Keyboard", "Shortcuts", "mod_key", Choice(&["Super", "Alt", "Ctrl", "Shift"]), "Super", "The Mod key", "Used by all shortcuts. Super is the Windows key."),
    s("Keyboard", "Shortcuts", "keys_at_login", Bool, "false", "Show the list of shortcuts after login", ""),
    s("Keyboard", "Shortcuts", "keys_unbound", Bool, "false", "List actions without a shortcut too", ""),
    s("Keyboard", "Typing", "repeat_delay", Int(100, 2000), "300", "Delay before a held key repeats (ms)", ""),
    s("Keyboard", "Typing", "repeat_rate", Int(1, 100), "40", "Repeats per second", ""),
    s("Keyboard", "Typing", "numlock", Bool, "true", "Num Lock on at start", ""),
    s("Mouse and touchpad", "Touchpad", "tp_tap", Bool, "true", "Tap to click", ""),
    s("Mouse and touchpad", "Touchpad", "tp_dwt", Bool, "true", "Ignore the touchpad while typing", ""),
    s("Mouse and touchpad", "Touchpad", "tp_dwtp", Bool, "false", "Ignore it while using the TrackPoint", ""),
    s("Mouse and touchpad", "Touchpad", "tp_drag", Bool, "true", "Tap and drag", ""),
    s("Mouse and touchpad", "Touchpad", "tp_draglock", Bool, "false", "Keep dragging when the finger lifts briefly", ""),
    s("Mouse and touchpad", "Touchpad", "tp_click", Choice(&["automatic", "by finger count", "by area"]), "automatic", "Right and middle click", "By finger count: two fingers for right, three for middle."),
    s("Mouse and touchpad", "Touchpad", "tp_tapmap", Choice(&["right, middle", "middle, right"]), "right, middle", "Tapping with two and three fingers", ""),
    s("Mouse and touchpad", "Touchpad", "tp_factor", Int(5, 1000), "100", "Touchpad scroll speed (%)", ""),
    s("Mouse and touchpad", "Touchpad", "tp_sideways", Int(5, 1000), "100", "Touchpad scroll speed sideways (%)", ""),
    s("Mouse and touchpad", "Touchpad", "tp_external", Bool, "false", "Turn it off while a mouse is connected", ""),
    s("Mouse and touchpad", "Touchpad", "tp_off", Bool, "false", "Turn the touchpad off", "Keep a mouse at hand."),
    s("Mouse and touchpad", "Touchpad", "tp_natural", Bool, "true", "Natural scrolling (touchpad)", ""),
    s("Mouse and touchpad", "Touchpad", "tp_speed", Int(-100, 100), "20", "Speed (touchpad)", "From -100 to 100."),
    s("Mouse and touchpad", "Touchpad", "tp_flat", Bool, "false", "Turn off acceleration (touchpad)", "The pointer then moves the same however fast you are."),
    s("Mouse and touchpad", "Touchpad", "tp_left", Bool, "false", "Left-handed (touchpad)", "Swaps the left and right button."),
    s("Mouse and touchpad", "Touchpad", "tp_middle", Bool, "false", "Left and right together make a middle click (touchpad)", ""),
    s("Mouse and touchpad", "Touchpad", "tp_scroll", Choice(&["automatic", "two fingers", "edge", "holding a button", "off"]), "automatic", "Scroll (touchpad) by", ""),
    s("Mouse and touchpad", "Touchpad", "tp_button", Choice(&["middle", "right", "back", "forward", "side", "extra"]), "middle", "Button to hold for scrolling (touchpad)", "Only when scrolling by holding a button."),
    s("Mouse and touchpad", "Touchpad", "tp_lock", Bool, "false", "Click that button instead of holding it (touchpad)", ""),
    s("Mouse and touchpad", "Mouse", "mouse_natural", Bool, "false", "Natural scrolling (mouse)", ""),
    s("Mouse and touchpad", "Mouse", "mouse_speed", Int(-100, 100), "0", "Speed (mouse)", "From -100 to 100."),
    s("Mouse and touchpad", "Mouse", "mouse_flat", Bool, "true", "Turn off acceleration (mouse)", "The pointer then moves the same however fast you are."),
    s("Mouse and touchpad", "Mouse", "mouse_left", Bool, "false", "Left-handed (mouse)", "Swaps the left and right button."),
    s("Mouse and touchpad", "Mouse", "mouse_middle", Bool, "false", "Left and right together make a middle click (mouse)", ""),
    s("Mouse and touchpad", "Mouse", "mouse_factor", Int(5, 1000), "100", "Wheel speed (%)", ""),
    s("Mouse and touchpad", "Mouse", "mouse_sideways", Int(5, 1000), "100", "Wheel speed sideways (%)", ""),
    s("Mouse and touchpad", "Mouse", "mouse_scroll", Choice(&["wheel", "holding a button"]), "wheel", "Scroll (mouse) by", ""),
    s("Mouse and touchpad", "Mouse", "mouse_button", Choice(&["middle", "right", "back", "forward", "side", "extra"]), "middle", "Button to hold for scrolling (mouse)", "Only when scrolling by holding a button."),
    s("Mouse and touchpad", "Mouse", "mouse_lock", Bool, "false", "Click that button instead of holding it (mouse)", ""),
    s("Mouse and touchpad", "Mouse", "mid_paste", Bool, "true", "Paste selected text with a middle click", ""),
    s("Mouse and touchpad", "Focus", "focus_mouse", Bool, "true", "Focus the window under the pointer", ""),
    s("Mouse and touchpad", "Focus", "focus_scroll", Int(0, 100), "0", "Even if the view has to scroll by (%)", "0 only focuses windows that are fully visible."),
    s("Mouse and touchpad", "Focus", "warp", Bool, "true", "Move the pointer to the focused window", ""),
    s("Mouse and touchpad", "Focus", "warp_mode", Choice(&["just inside", "to its middle", "always to its middle"]), "just inside", "Where to", ""),
    s("Mouse and touchpad", "Cursor", "cursor_theme", Cursor, "Adwaita", "Cursor theme", ""),
    s("Mouse and touchpad", "Cursor", "cursor_size", Int(12, 96), "24", "Cursor size", ""),
    s("Mouse and touchpad", "Cursor", "cursor_hide", Bool, "true", "Hide the cursor while typing", ""),
    s("Mouse and touchpad", "Cursor", "cursor_after", Int(0, 600), "5", "Hide the cursor when it rests for (seconds)", "0 never hides it."),
    s("Other pointers", "TrackPoint", "point_natural", Bool, "false", "Natural scrolling (TrackPoint)", ""),
    s("Other pointers", "TrackPoint", "point_speed", Int(-100, 100), "0", "Speed (TrackPoint)", "From -100 to 100."),
    s("Other pointers", "TrackPoint", "point_flat", Bool, "false", "Turn off acceleration (TrackPoint)", "The pointer then moves the same however fast you are."),
    s("Other pointers", "TrackPoint", "point_left", Bool, "false", "Left-handed (TrackPoint)", "Swaps the left and right button."),
    s("Other pointers", "TrackPoint", "point_middle", Bool, "false", "Left and right together make a middle click (TrackPoint)", ""),
    s("Other pointers", "TrackPoint", "point_scroll", Choice(&["automatic", "holding a button", "off"]), "automatic", "Scroll (TrackPoint) by", ""),
    s("Other pointers", "TrackPoint", "point_button", Choice(&["middle", "right", "back", "forward", "side", "extra"]), "middle", "Button to hold for scrolling (TrackPoint)", "Only when scrolling by holding a button."),
    s("Other pointers", "TrackPoint", "point_lock", Bool, "false", "Click that button instead of holding it (TrackPoint)", ""),
    s("Other pointers", "TrackPoint", "point_off", Bool, "false", "Turn it off (TrackPoint)", ""),
    s("Other pointers", "Trackball", "ball_natural", Bool, "false", "Natural scrolling (trackball)", ""),
    s("Other pointers", "Trackball", "ball_speed", Int(-100, 100), "0", "Speed (trackball)", "From -100 to 100."),
    s("Other pointers", "Trackball", "ball_flat", Bool, "false", "Turn off acceleration (trackball)", "The pointer then moves the same however fast you are."),
    s("Other pointers", "Trackball", "ball_left", Bool, "false", "Left-handed (trackball)", "Swaps the left and right button."),
    s("Other pointers", "Trackball", "ball_middle", Bool, "false", "Left and right together make a middle click (trackball)", ""),
    s("Other pointers", "Trackball", "ball_scroll", Choice(&["automatic", "holding a button", "off"]), "automatic", "Scroll (trackball) by", ""),
    s("Other pointers", "Trackball", "ball_button", Choice(&["middle", "right", "back", "forward", "side", "extra"]), "middle", "Button to hold for scrolling (trackball)", "Only when scrolling by holding a button."),
    s("Other pointers", "Trackball", "ball_lock", Bool, "false", "Click that button instead of holding it (trackball)", ""),
    s("Other pointers", "Trackball", "ball_off", Bool, "false", "Turn it off (trackball)", ""),
    s("Other pointers", "Drawing tablet", "pen_map", Text, "", "Draws on the monitor", "A name like DP-1, or “focused”. Empty covers all monitors."),
    s("Other pointers", "Drawing tablet", "pen_matrix", Text, "", "Calibration (tablet)", "Six numbers, as for libinput."),
    s("Other pointers", "Drawing tablet", "pen_left", Bool, "false", "Left-handed (tablet)", "Turns the tablet around."),
    s("Other pointers", "Drawing tablet", "pen_off", Bool, "false", "Turn it off (tablet)", ""),
    s("Other pointers", "Touchscreen", "touch_map", Text, "", "Belongs to the monitor", "A name like eDP-1. Empty lets niri choose."),
    s("Other pointers", "Touchscreen", "touch_matrix", Text, "", "Calibration (touchscreen)", "Six numbers, as for libinput."),
    s("Other pointers", "Touchscreen", "touch_off", Bool, "false", "Turn it off (touchscreen)", ""),
    s("Power", "When you step away", "lock_after", Int(0, 600), "5", "Lock the screen after (minutes)", "0 means never."),
    s("Power", "When you step away", "screen_off_after", Int(0, 600), "6", "Turn the screen off after (minutes)", "0 means never."),
    s("Power", "When you step away", "sleep_after", Int(0, 600), "0", "Sleep after (minutes)", "0 means never."),
    s("Power", "When you step away", "lock_on_sleep", Bool, "true", "Lock the screen before sleeping", ""),
    s("Power", "When you step away", "lock_look", Choice(&["login screen", "desktop"]), "login screen", "The lock screen looks like", "Wallpaper and colors of the login screen or of your desktop. The layout is the login screen's: change it in SDDM Studio."),
    s("Power", "When you step away", "power_key", Choice(&["sleep", "shut down"]), "sleep", "Power button", ""),
    s("Power", "Run a command", "lid_close", Text, "", "When the lid closes", "For example: ~/.config/niri-arch/bin/nr-lock"),
    s("Power", "Run a command", "lid_open", Text, "", "When the lid opens", ""),
    s("Power", "Run a command", "tablet_on", Text, "", "When it turns into a tablet", "For computers that fold over."),
    s("Power", "Run a command", "tablet_off", Text, "", "When it turns back into a laptop", ""),
    s("Startup", "Desktop", "x11", Bool, "true", "Run older apps made for X11", "Needs a new login."),
    s("Startup", "Desktop", "x11_path", Text, "", "Program for X11 apps", "Empty uses xwayland-satellite."),
    s("Startup", "Desktop", "config_notice", Bool, "true", "Tell me about mistakes in niri's config", ""),
    s("Advanced", "Windows and lid", "keep_laptop_panel_on_when_lid_is_closed", Bool, "false", "Keep the laptop screen on when the lid closes", ""),
    s("Advanced", "Windows and lid", "honor_xdg_activation_with_invalid_serial", Bool, "false", "Let apps come to the front more freely", "Helps when clicking a notification doesn't open its app."),
    s("Advanced", "Windows and lid", "strict_new_window_focus_policy", Bool, "false", "Only focus new windows that ask properly", "Stops windows from popping up in front while you type."),
    s("Advanced", "Windows and lid", "deactivate_unfocused_windows", Bool, "false", "Tell apps when they lose the focus", "Fixes blurry or paused Chromium and Electron apps."),
    s("Advanced", "Graphics problems", "disable_cursor_plane", Bool, "false", "Draw the pointer with everything else", "For a flickering or missing pointer."),
    s("Advanced", "Graphics problems", "disable_direct_scanout", Bool, "false", "Don't show fullscreen windows directly", "For flicker in fullscreen."),
    s("Advanced", "Graphics problems", "enable_overlay_planes", Bool, "false", "Use overlay planes", "Can save power, or cause dropped frames."),
    s("Advanced", "Graphics problems", "restrict_primary_scanout_to_matching_format", Bool, "false", "Be strict about picture formats", "For a fullscreen window in wrong colors or slow."),
    s("Advanced", "Graphics problems", "keep_max_bpc_unchanged", Bool, "false", "Leave the color depth of the monitor alone", "For a monitor that stays black."),
    s("Advanced", "Graphics problems", "wait_for_frame_completion_before_queueing", Bool, "false", "Wait for each picture to be finished", "For stutter on some NVIDIA cards."),
    s("Advanced", "Graphics problems", "emulate_zero_presentation_time", Bool, "false", "Ignore the driver's timing", "For drivers that report wrong times."),
    s("Advanced", "Graphics problems", "skip_cursor_only_updates_during_vrr", Bool, "false", "Pointer doesn't raise the refresh rate", "With variable refresh rate."),
    s("Advanced", "Graphics problems", "disable_resize_throttling", Bool, "false", "Send every step of a resize to the app", ""),
    s("Advanced", "Graphics problems", "disable_transactions", Bool, "false", "Don't resize neighboring windows in step", ""),
    s("Advanced", "Graphics problems", "disable_monitor_names", Bool, "false", "Ignore make and model of monitors", "For two monitors with the same serial number."),
    s("Advanced", "Graphics problems", "force_disable_connectors_on_resume", Bool, "false", "Restart the monitors after sleep", "For a black screen after waking up."),
    s("Advanced", "Screen sharing", "force_pipewire_invalid_modifier", Bool, "false", "Use the simplest format for screen sharing", "For a black picture in calls."),
    s("Advanced", "Screen sharing", "dbus_interfaces_in_non_session_instances", Bool, "false", "Offer screen sharing in a nested niri", "For developers."),
    s("Advanced", "Screen sharing", "preview_render", Choice(&["off", "as in screen sharing", "as in screenshots"]), "off", "Show what others would see", "To check which windows are hidden."),
    s("Advanced", "Graphics card", "render_device", Text, "", "Draw with this card", "Like /dev/dri/renderD129. Needs a new login."),
    s("Advanced", "Graphics card", "ignored_devices", Text, "", "Leave these cards alone", "Paths separated by commas. Needs a new login."),
    s("Displays", "Night light", "night_light", Bool, "false", "Warmer colors at night", ""),
    s("Displays", "Night light", "night_temp", Int(1500, 6400), "4000", "Color temperature", "Lower is warmer. Daylight is 6500."),
    s("Displays", "Night light", "night_start", Text, "20:00", "Night light from", ""),
    s("Displays", "Night light", "night_end", Text, "07:00", "Night light until", ""),
    s("Dock", "Dock", "dock", Choice(&["off", "always", "hide until needed"]), "hide until needed", "Show the dock", "Hidden, it comes when you push the pointer to its edge, in the overview and on an empty workspace."),
    s("Dock", "Dock", "dock_edge", Choice(&["bottom", "left", "right"]), "bottom", "Edge of the screen", ""),
    s("Dock", "Dock", "dock_size", Int(24, 80), "40", "Icon size", ""),
    s("Dock", "Dock", "dock_opacity", Int(20, 100), "92", "Dock opacity (%)", ""),
    s("Dock", "Dock", "dock_running", Bool, "true", "Show open apps that aren't pinned", ""),
    s("Dock", "Dock", "dock_apps", Bool, "true", "Show the app launcher button", ""),
    s("Colors", "Wallpaper", "wall_every", Choice(&["never", "5 minutes", "15 minutes", "30 minutes", "1 hour", "3 hours"]), "never", "Change the wallpaper every", "Picks a random one from Pictures/Wallpapers and the included ones."),
    s("Screenshots", "Camera button on the bar", "shot_click", Choice(&["choose an area", "window", "whole screen", "menu"]), "choose an area", "When clicked", "A right-click always opens the menu."),
    s("Screenshots", "Pictures", "shot_folder", Text, "~/Pictures/Screenshots", "Save in", "A folder. ~ is your home folder."),
    s("Screenshots", "Pictures", "shot_pointer", Bool, "false", "Include the mouse pointer", "For the camera button. In the area picker, P switches it."),
    s("Screenshots", "Text from the screen", "ocr_lang", Text, "eng", "Language of the text", "Mod+Shift+X copies text from the screen. Join several with +, such as eng+hin. Each needs its package, such as tesseract-data-hin."),
    s("Clock and weather", "Calendar and clock", "week_start", Choice(&["monday", "saturday", "sunday"]), "monday", "First day of the week", ""),
    s("Clock and weather", "Calendar and clock", "week_numbers", Bool, "false", "Show week numbers", ""),
    s("Clock and weather", "Calendar and clock", "clock_24", Bool, "true", "24-hour time", "In the calendar, clocks and alarms. The bar has its own format under Waybar."),
    s("Clock and weather", "Calendar and clock", "remind", Int(0, 1440), "10", "Remind me before events (minutes)", "For events without a reminder of their own. 0 means never."),
    s("Clock and weather", "Weather", "weather_units", Choice(&["celsius", "fahrenheit"]), "celsius", "Temperature in", ""),
    s("Notifications", "Look", "noti_position", Choice(&["top right", "top center", "top left", "bottom right", "bottom center", "bottom left"]), "top right", "Position of notifications", ""),
    s("Notifications", "Look", "noti_timeout", Int(0, 120), "6", "Hide after (seconds)", "Urgent ones stay until you dismiss them. 0 keeps all of them."),
    s("Notifications", "Look", "noti_max", Int(1, 20), "5", "Most shown at once", ""),
    s("Notifications", "Look", "noti_width", Int(200, 800), "360", "Notification width", ""),
    s("Notifications", "Look", "noti_font_size", Int(8, 24), "11", "Notification text size", ""),
    s("Notifications", "Look", "noti_radius", Int(0, 40), "14", "Notification corner radius", ""),
    s("Terminal", "kitty", "term_font", Font, "JetBrainsMono Nerd Font", "Terminal font", "Use a monospace font."),
    s("Terminal", "kitty", "term_font_size", Int(6, 40), "12", "Terminal text size", ""),
    s("Terminal", "kitty", "term_opacity", Int(10, 100), "82", "Terminal opacity (%)", "New windows only."),
    s("Terminal", "kitty", "term_padding", Int(0, 60), "12", "Space around the text", ""),
    s("Terminal", "kitty", "term_cursor", Choice(&["beam", "block", "underline"]), "beam", "Cursor shape", ""),
    s("Terminal", "kitty", "term_scrollback", Int(0, 1_000_000), "10000", "Lines of history", ""),
    s("Updates", "New versions of niri-arch", "release_check", Bool, "true", "Tell me about new versions", "Asks GitHub every few hours. A notification comes once, and the bar counts it."),
    s("Privacy", "Clipboard and screen sharing", "clip_history", Bool, "true", "Remember what you copy", "Mod+Y opens the history."),
    s("Privacy", "Clipboard and screen sharing", "private_apps", Text, "", "Hide these apps from screen sharing", "App IDs separated by commas, for example org.telegram.desktop. Run niri msg windows to see them."),
    s("Waybar", "Shape", "bar_style", Style, "bar", "Bar style", "Mod+Ctrl+T switches it too. The settings below still count."),
    s("Waybar", "Shape", "bar_show", Choice(&["always", "only in the overview"]), "always", "Show the bar", "The overview opens with Mod+O or the top left corner. Mod+Ctrl+B hides the bar for now."),
    s("Waybar", "Shape", "bar_fold", Bool, "false", "Fold the system group", "Shows one icon. Pointing at it opens the rest."),
    s("Waybar", "Shape", "bar_position", Choice(&["top", "bottom"]), "top", "Bar position", ""),
    s("Waybar", "Shape", "bar_floating", Bool, "true", "Floating bar", "Off attaches it to the edge of the screen."),
    s("Waybar", "Shape", "bar_height", Int(24, 72), "38", "Bar height", ""),
    s("Waybar", "Shape", "bar_margin", Int(0, 60), "8", "Distance from the screen edge", "Only when floating."),
    s("Waybar", "Shape", "bar_side_margin", Int(0, 800), "12", "Distance from the sides", "Only when floating."),
    s("Waybar", "Shape", "bar_radius", Int(0, 40), "14", "Bar corner radius", "Only when floating."),
    s("Waybar", "Shape", "bar_opacity", Int(0, 100), "72", "Bar opacity (%)", ""),
    s("Waybar", "Text", "bar_font", Font, "Inter", "Bar font", ""),
    s("Waybar", "Text", "bar_font_size", Int(9, 24), "13", "Bar text size", ""),
    s("Waybar", "Text", "clock", Text, "%a %d %b   %H:%M", "Clock format", "%H:%M gives 21:05, %I:%M %p gives 09:05 PM, %a %d %b gives Fri 25 Dec."),
    s("Waybar", "Text", "title_length", Int(5, 200), "42", "Longest window title", "In characters."),
    s("Waybar", "Workspaces", "ws_style", Choice(&["numbers", "dots"]), "numbers", "Workspace style", ""),
    s("Waybar", "Workspaces", "ws_all", Bool, "false", "Show the workspaces of every monitor", ""),
    s("Rofi", "Shape", "rofi_position", Choice(&["center", "top"]), "center", "Launcher position", ""),
    s("Rofi", "Shape", "rofi_width", Int(300, 1800), "640", "Launcher width", ""),
    s("Rofi", "Shape", "rofi_lines", Int(1, 20), "7", "Rows", ""),
    s("Rofi", "Shape", "rofi_columns", Int(1, 6), "1", "Columns", ""),
    s("Rofi", "Shape", "rofi_radius", Int(0, 40), "18", "Launcher corner radius", ""),
    s("Rofi", "Shape", "rofi_opacity", Int(20, 100), "85", "Launcher opacity (%)", ""),
    s("Rofi", "Content", "rofi_font", Font, "Inter", "Launcher font", ""),
    s("Rofi", "Content", "rofi_font_size", Int(8, 28), "12", "Launcher text size", ""),
    s("Rofi", "Content", "rofi_icons", Bool, "true", "Show app icons", ""),
    s("Rofi", "Content", "rofi_icon_size", Int(12, 96), "28", "Icon size", ""),
    s("Rofi", "Content", "rofi_placeholder", Text, "Search", "Text in the empty search box", ""),
    s("Rofi", "Content", "rofi_tabs", Bool, "true", "Show the tabs at the bottom", "Apps, Run, Windows and Files. Ctrl+Tab switches either way."),
    s("Rofi", "Content", "rofi_matching", Choice(&["fuzzy", "normal", "prefix"]), "fuzzy", "Search method", "“fuzzy” finds Firefox when you type ffx."),
];

pub fn setting(key: &str) -> &'static Setting {
    SCHEMA.iter().find(|s| s.key == key).unwrap_or_else(|| panic!("unknown setting {key}"))
}

/// Waybar modules people can arrange, and what to call them
pub static MODULES: &[(&str, &str)] = &[
    ("custom/launcher", "App launcher"), ("niri/workspaces", "Workspaces"), ("niri/window", "Window title"), ("clock", "Clock"),
    ("custom/dnd", "Do not disturb"), ("mpris", "Now playing"), ("privacy", "Screen share and mic"), ("group/system", "System group"),
    ("group/devices", "Device group"), ("tray", "Tray icons"), ("idle_inhibitor", "Stay awake"), ("custom/power", "Power menu"),
    ("custom/updates", "Updates"), ("cpu", "Processor"), ("memory", "Memory"), ("temperature", "Heat warning"),
    ("niri/language", "Keyboard layout"), ("bluetooth", "Bluetooth"), ("network", "Network"), ("pulseaudio", "Volume"),
    ("backlight", "Brightness"), ("battery", "Battery"), ("custom/weather", "Weather"),
    ("custom/next", "Timer and next event"), ("custom/screenshot", "Screenshot"),
    ("group/tools", "Tools group"), ("group/links", "Pinned apps"), ("wlr/taskbar", "Open windows"), ("custom/clipboard", "Clipboard"),
    ("custom/wallpaper", "Wallpaper"), ("custom/style", "Bar style"), ("custom/mode", "Light or dark"), ("custom/keys", "Shortcuts"), ("custom/night", "Night light"),
    ("power-profiles-daemon", "Power mode"), ("custom/settings", "Settings"), ("custom/emoji", "Emoji"), ("custom/calc", "Calculator"), ("custom/game", "Game mode"), ("disk", "Disk space"),
];
pub static AREAS: &[(&str, &str, &[&str])] = &[
    ("modules-left", "Left", &["custom/launcher", "niri/workspaces", "niri/window"]),
    ("modules-center", "Center", &["clock", "custom/weather", "custom/next", "custom/dnd"]),
    ("modules-right", "Right", &["mpris", "privacy", "group/tools", "group/system", "group/devices", "custom/screenshot", "tray", "idle_inhibitor", "custom/power"]),
    ("group/system", "System group", &["custom/updates", "cpu", "memory", "temperature"]),
    ("group/devices", "Device group", &["niri/language", "bluetooth", "network", "pulseaudio", "backlight", "battery"]),
    ("group/tools", "Tools group", &["custom/clipboard", "custom/emoji", "custom/calc", "custom/game", "custom/wallpaper", "custom/style", "custom/mode", "custom/night", "power-profiles-daemon", "custom/keys", "custom/settings"]),
];
type Layout = (&'static str, &'static [(&'static str, &'static [&'static str])]);
/// Ready-made places for the modules
pub static LAYOUTS: &[Layout] = &[
    ("Standard", &[]),
    ("Workspaces in the middle", &[
        ("modules-left", &["custom/launcher", "clock", "custom/weather", "custom/next", "custom/dnd"]),
        ("modules-center", &["niri/workspaces"]),
    ]),
    ("Taskbar", &[
        ("modules-left", &["custom/launcher", "group/links", "wlr/taskbar"]),
        ("modules-center", &["niri/workspaces"]),
        ("modules-right", &["privacy", "group/tools", "group/system", "group/devices", "tray", "custom/screenshot", "custom/weather", "custom/next", "clock", "custom/dnd", "custom/power"]),
    ]),
    ("Minimal", &[
        ("modules-left", &["niri/workspaces"]),
        ("modules-center", &["clock"]),
        ("modules-right", &["privacy", "custom/next", "group/devices", "custom/power"]),
    ]),
];
/// Shipped bar styles: file, name, and whether the bar is drawn as separate pieces
pub static STYLES: &[(&str, &str, bool)] = &[
    ("bar", "One bar", false), ("islands", "Islands", true), ("bubbles", "Bubbles", true), ("outline", "Outline", true),
    ("blocks", "Color blocks", true), ("glass", "Glass", false), ("underline", "Underline", false), ("clear", "Clear", true),
];
/// The styles above, then your own: waybar/styles/my-*.css
pub fn styles() -> Vec<(String, String)> {
    let mut own: Vec<_> = fs::read_dir(config_dir().join("waybar/styles")).into_iter().flatten().flatten()
        .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".css")?.to_owned()))
        .filter(|n| is_own_style(n))
        .map(|n| (n.clone(), n[3..4].to_uppercase() + &n[4..].replace(['-', '_'], " ")))
        .collect();
    own.sort();
    STYLES.iter().map(|s| (s.0.to_owned(), s.1.to_owned())).chain(own).collect()
}
fn is_own_style(name: &str) -> bool {
    name.len() > 3 && name.starts_with("my-") && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
}
/// The chosen style, if it still exists, and whether it has separate pieces
fn style(d: &Data) -> (String, bool) {
    let name = d.get("bar_style");
    if let Some(s) = STYLES.iter().find(|s| s.0 == name) {
        return (s.0.into(), s.2);
    }
    match fs::read_to_string(config_dir().join(format!("waybar/styles/{name}.css"))) {
        Ok(text) if is_own_style(name) => (name.into(), text.contains("nr:pieces")),
        _ => ("bar".into(), false),
    }
}
/// An app on the bar
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
    pub name: String,
    /// Desktop file
    pub app: String,
    /// Picture file
    pub icon: String,
}
pub fn module_name(id: &str) -> &'static str {
    MODULES.iter().find(|m| m.0 == id).map(|m| m.1).unwrap_or("?")
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Screen {
    pub mode: String,
    pub scale: String,
    pub transform: String,
    pub position: Option<(i32, i32)>,
    pub vrr: bool,
    /// Not only for windows that ask for it
    pub vrr_always: bool,
    pub off: bool,
    pub focus: bool,
    /// A mode the monitor doesn't offer, and a full modeline
    pub custom: String,
    pub modeline: String,
    /// Different from the other monitors. Empty: the same
    pub gaps: String,
    pub width: String,
    pub center: String,
    pub backdrop: String,
    pub corners: String,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub values: BTreeMap<String, String>,
    pub bar: BTreeMap<String, Vec<String>>,
    pub outputs: BTreeMap<String, Screen>,
    /// (keys, command)
    pub binds: Vec<(String, String)>,
    pub startup: Vec<String>,
    pub rules: Vec<compositor::Rule>,
    pub spaces: Vec<compositor::Space>,
    pub panels: Vec<compositor::Panel>,
    pub blur_apps: Vec<compositor::BlurApp>,
    /// Environment variables
    pub env: Vec<(String, String)>,
    /// Apps pinned to the bar
    pub links: Vec<Link>,
    /// Apps pinned to the dock. None: the usual ones, until someone changes them
    pub dock: Option<Vec<Link>>,
}

impl Data {
    /// Is the module on the bar, directly or in a group that is?
    pub fn shows(&self, module: &str) -> bool {
        let top = |m: &str| AREAS[..3].iter().any(|a| self.area(a.0).iter().any(|x| x == m));
        top(module) || AREAS[3..].iter().any(|a| top(a.0) && self.area(a.0).iter().any(|x| x == module))
    }
    pub fn use_layout(&mut self, layout: &Layout) {
        for (area, _, _) in &AREAS[..3] {
            self.bar.remove(*area);
        }
        for (area, modules) in layout.1 {
            self.set_area(area, modules.iter().map(|m| m.to_string()).collect());
        }
    }
    pub fn get(&self, key: &str) -> &str {
        self.values.get(key).map(String::as_str).unwrap_or(setting(key).default)
    }
    pub fn set(&mut self, key: &str, value: &str) {
        if value == setting(key).default {
            self.values.remove(key);
        } else {
            self.values.insert(key.into(), value.into());
        }
    }
    pub fn area(&self, area: &str) -> Vec<String> {
        let default = AREAS.iter().find(|a| a.0 == area).map(|a| a.2).unwrap_or(&[]);
        self.bar.get(area).cloned().unwrap_or_else(|| default.iter().map(|m| m.to_string()).collect())
    }
    pub fn set_area(&mut self, area: &str, modules: Vec<String>) {
        if AREAS.iter().any(|a| a.0 == area && modules == a.2) {
            self.bar.remove(area);
        } else {
            self.bar.insert(area.into(), modules);
        }
    }
    pub(crate) fn on(&self, key: &str) -> bool {
        self.get(key) == "true"
    }
    pub(crate) fn number(&self, key: &str) -> Res<i64> {
        self.get(key).parse().map_err(|_| format!("“{}” must be a number.", setting(key).label))
    }
    pub(crate) fn percent(&self, key: &str) -> Res<String> {
        Ok(decimal(self.number(key)? as f64 / 100.0))
    }
    pub(crate) fn any(&self, keys: &[&str]) -> bool {
        keys.iter().any(|k| self.values.contains_key(*k))
    }
    /// Drop anything this version doesn't know.
    fn clean(mut self) -> Self {
        for (old, new) in [("tap", "tp_tap"), ("dwt", "tp_dwt")] {
            if let Some(v) = self.values.remove(old) {
                self.values.insert(new.into(), v);
            }
        }
        self.values.retain(|k, _| SCHEMA.iter().any(|s| s.key == k));
        self.bar.retain(|k, _| AREAS.iter().any(|a| a.0 == k));
        for list in self.bar.values_mut() {
            list.retain(|m| MODULES.iter().any(|x| x.0 == m));
        }
        self
    }
}

// ---------- writers ----------
/// Always with a decimal point, as niri's config wants.
pub(crate) fn decimal(n: f64) -> String {
    format!("{:?}", (n * 1000.0).round() / 1000.0)
}
/// A quoted string for KDL, CSS and rasi.
pub(crate) fn q(text: &str) -> Res<String> {
    if text.chars().any(char::is_control) {
        return Err("Text must fit on one line.".into());
    }
    Ok(format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")))
}
pub(crate) fn flag(name: &str, on: bool) -> String {
    if on { name.into() } else { format!("{name} false") }
}
pub(crate) fn section(out: &mut Vec<String>, name: &str, rows: Vec<String>) {
    if !rows.is_empty() {
        out.push(format!("{name} {{"));
        out.extend(rows.into_iter().map(|r| format!("    {r}")));
        out.push("}".into());
    }
}

fn column_part(name: &str) -> &'static str {
    match name { "one third" => "0.33333", "two thirds" => "0.66667", "full" => "1.0", _ => "0.5" }
}
fn column_center(name: &str) -> &'static str {
    match name { "never" => "never", "always" => "always", _ => "on-overflow" }
}

pub fn niri(d: &Data) -> Res<String> {
    let mut out = vec!["// Written by Desktop Studio. Your own settings belong in local.kdl, which wins over this file.".to_owned()];
    let set = |k: &str| d.values.contains_key(k);

    let mut rows = vec![];
    if set("gaps") {
        rows.push(format!("gaps {}", d.number("gaps")?));
    }
    if set("column_width") {
        let part = column_part(d.get("column_width"));
        rows.push(format!("default-column-width {{ proportion {part}; }}"));
    }
    if set("center") {
        rows.push(format!("center-focused-column \"{}\"", column_center(d.get("center"))));
    }
    if set("center_single") {
        rows.push(flag("always-center-single-column", d.on("center_single")));
    }
    compositor::layout(d, &mut rows)?;
    section(&mut out, "layout", rows);
    if set("no_csd") {
        out.push(flag("prefer-no-csd", d.on("no_csd")));
    }

    if set("shot_folder") {
        out.push(format!("screenshot-path {}", q(&format!("{}/%Y-%m-%d_%H-%M-%S.png", shot_folder(d)?.replace('%', "%%")))?));
    }
    // The calendar popup hangs from the clock, so it follows the bar
    if d.get("bar_position") == "bottom" {
        section(&mut out, "window-rule", vec!["match app-id=r#\"^io\\.github\\.abijspy\\.DesktopPanel$\"#".into(), "default-floating-position x=0 y=8 relative-to=\"bottom\"".into()]);
    }
    if set("radius") {
        section(&mut out, "window-rule", vec![format!("geometry-corner-radius {}", d.number("radius")?)]);
    }
    if set("inactive_opacity") {
        section(&mut out, "window-rule", vec!["match is-focused=false".into(), format!("opacity {}", d.percent("inactive_opacity")?)]);
    }
    if style(d).1 || d.get("bar_show") != "always" {
        // The blur would fill the gaps between the pieces, and stay behind when the bar hides
        section(&mut out, "layer-rule", vec!["match namespace=\"^waybar$\"".into(), "geometry-corner-radius 0".into(), "background-effect { blur false; }".into()]);
    } else if d.any(&["bar_radius", "bar_floating"]) {
        let radius = if d.on("bar_floating") { d.number("bar_radius")? } else { 0 };
        section(&mut out, "layer-rule", vec!["match namespace=\"^waybar$\"".into(), format!("geometry-corner-radius {radius}")]);
    }
    if set("rofi_radius") {
        section(&mut out, "layer-rule", vec!["match namespace=\"^rofi$\"".into(), format!("geometry-corner-radius {}", d.number("rofi_radius")?)]);
    }
    let private: Vec<String> = d.get("private_apps").split(',').map(str::trim).filter(|a| !a.is_empty()).map(regex_lite::escape).collect();
    if !private.is_empty() {
        section(&mut out, "window-rule", vec![format!("match app-id={}", q(&format!("^({})$", private.join("|")))?), "block-out-from \"screen-capture\"".into()]);
    }

    compositor::rest(d, &mut out)?;

    let mut input = vec![];
    let mut keyboard = vec![];
    let mut xkb = vec![];
    for (key, name) in [("layouts", "layout"), ("variants", "variant"), ("xkb_options", "options")] {
        if !d.get(key).trim().is_empty() {
            xkb.push(format!("{name} {}", q(d.get(key).trim())?));
        }
    }
    compositor::input(d, &mut input, &mut keyboard, &mut xkb)?;
    if !xkb.is_empty() {
        keyboard.push(format!("xkb {{ {}; }}", xkb.join("; ")));
    }
    for (key, name) in [("repeat_delay", "repeat-delay"), ("repeat_rate", "repeat-rate")] {
        if set(key) {
            keyboard.push(format!("{name} {}", d.number(key)?));
        }
    }
    if set("numlock") {
        keyboard.push(flag("numlock", d.on("numlock")));
    }
    if !keyboard.is_empty() {
        input.push(format!("keyboard {{ {}; }}", keyboard.join("; ")));
    }
    if d.get("power_key") == "shut down" {
        input.push("disable-power-key-handling".into());
    }
    section(&mut out, "input", input);

    let mut cursor = vec![];
    if set("cursor_theme") {
        cursor.push(format!("xcursor-theme {}", q(d.get("cursor_theme"))?));
    }
    if set("cursor_size") {
        cursor.push(format!("xcursor-size {}", d.number("cursor_size")?));
    }
    if set("cursor_hide") {
        cursor.push(flag("hide-when-typing", d.on("cursor_hide")));
    }
    if set("cursor_after") {
        // There is no word for "never", so that is about 49 days
        cursor.push(format!("hide-after-inactive-ms {}", match d.number("cursor_after")? { 0 => 4_294_967_295, n => n * 1000 }));
    }
    section(&mut out, "cursor", cursor);

    for (name, screen) in &d.outputs {
        let mut rows = vec![];
        if !screen.modeline.trim().is_empty() {
            rows.push(compositor::modeline(&screen.modeline)?);
        } else if !screen.custom.trim().is_empty() {
            rows.push(compositor::custom_mode(&screen.custom)?);
        } else if !screen.mode.is_empty() {
            rows.push(format!("mode {}", q(&screen.mode)?));
        }
        if !screen.scale.is_empty() {
            rows.push(format!("scale {}", decimal(screen.scale.parse().map_err(|_| "The scale must be a number.")?)));
        }
        if !screen.transform.is_empty() && screen.transform != "normal" {
            rows.push(format!("transform {}", q(&screen.transform)?));
        }
        if let Some((x, y)) = screen.position {
            rows.push(format!("position x={x} y={y}"));
        }
        if screen.vrr {
            rows.push(if screen.vrr_always { "variable-refresh-rate" } else { "variable-refresh-rate on-demand=true" }.into());
        }
        if screen.focus {
            rows.push("focus-at-startup".into());
        }
        if screen.off {
            rows.push("off".into());
        }
        let mut own = vec![];
        if !screen.gaps.trim().is_empty() {
            own.push(format!("gaps {};", screen.gaps.trim().parse::<u16>().map_err(|_| "The gap for a monitor must be a number.")?));
        }
        if !screen.width.is_empty() {
            own.push(format!("default-column-width {{ proportion {}; }};", column_part(&screen.width)));
        }
        if !screen.center.is_empty() {
            own.push(format!("center-focused-column \"{}\";", column_center(&screen.center)));
        }
        if !own.is_empty() {
            rows.push(format!("layout {{ {} }}", own.join(" ")));
        }
        if !screen.backdrop.trim().is_empty() {
            if !is_color(screen.backdrop.trim()) {
                return Err(format!("“{}” isn't a color. Write it like #1e1e2e.", screen.backdrop.trim()));
            }
            rows.push(format!("backdrop-color \"{}\"", screen.backdrop.trim()));
        }
        if !screen.corners.is_empty() {
            rows.push(format!("hot-corners {{ {}; }}", screen.corners));
        }
        section(&mut out, &format!("output {}", q(name)?), rows);
    }

    let keys_ok = Regex::new(r"^[A-Za-z0-9_+]+$").unwrap();
    let (mut binds, mut seen) = (vec![], BTreeSet::new());
    for (keys, command) in &d.binds {
        let (keys, command) = (keys.replace(' ', ""), command.trim());
        if keys.is_empty() && command.is_empty() {
            continue;
        }
        if keys.is_empty() || command.is_empty() {
            return Err("Every shortcut needs both keys and a command.".into());
        }
        if !keys_ok.is_match(&keys) {
            return Err(format!("“{keys}” isn't a key combination. Write it like Mod+G or Mod+Shift+F5."));
        }
        if !seen.insert(keys.to_lowercase()) {
            return Err(format!("{keys} is used twice."));
        }
        binds.push(format!("{keys} {{ spawn-sh {}; }}", q(command)?));
    }
    section(&mut out, "binds", binds);
    for command in d.startup.iter().map(|c| c.trim()).filter(|c| !c.is_empty()) {
        out.push(format!("spawn-sh-at-startup {}", q(command)?));
    }
    Ok(out.join("\n") + "\n")
}

pub fn waybar_json(d: &Data) -> Res<String> {
    let mut out = Map::new();
    let floating = d.on("bar_floating");
    if d.any(&["bar_position", "bar_margin", "bar_floating"]) {
        let edge = if floating { d.number("bar_margin")? } else { 0 };
        let top = d.get("bar_position") == "top";
        out.insert("position".into(), json!(d.get("bar_position")));
        out.insert("margin-top".into(), json!(if top { edge } else { 0 }));
        out.insert("margin-bottom".into(), json!(if top { 0 } else { edge }));
    }
    if d.any(&["bar_side_margin", "bar_floating"]) {
        let side = if floating { d.number("bar_side_margin")? } else { 0 };
        out.insert("margin-left".into(), json!(side));
        out.insert("margin-right".into(), json!(side));
    }
    if d.any(&["bar_height"]) {
        out.insert("height".into(), json!(d.number("bar_height")?));
    }
    if d.any(&["clock"]) {
        let text = d.get("clock");
        // Every % must start a code that the clock library knows, or Waybar would not start.
        let mut chars = text.chars();
        let mut valid = text.contains('%') && !text.contains(['{', '}']);
        while let Some(c) = chars.next() {
            if c == '%' {
                valid &= chars.next().is_some_and(|n| "aAbBcCdDeFgGhHIjmMnpPrRSTuUVwWxXyYzZ%".contains(n));
            }
        }
        if !valid {
            return Err("The clock format isn't valid. Use codes like %H:%M and %d %b.".into());
        }
        out.insert("clock".into(), json!({ "format": format!("{{:{text}}}") }));
    }
    if d.any(&["title_length"]) {
        out.insert("niri/window".into(), json!({ "max-length": d.number("title_length")? }));
    }
    if d.any(&["ws_style", "ws_all"]) {
        out.insert("niri/workspaces".into(), json!({ "format": if d.get("ws_style") == "dots" { "" } else { "{value}" }, "all-outputs": d.on("ws_all") }));
    }
    if d.get("bar_show") != "always" {
        // nr-bar shows it while the overview is open. It then floats above the windows.
        out.insert("start_hidden".into(), json!(true));
        out.insert("exclusive".into(), json!(false));
    }
    if d.on("bar_fold") {
        let mut inside = d.area("group/system");
        inside.insert(0, "custom/system".into());
        out.insert("group/system".into(), json!({ "modules": inside, "drawer": { "transition-duration": 250, "transition-left-to-right": false } }));
    }
    if d.links.len() > 12 {
        return Err("The bar has room for 12 pinned apps.".into());
    }
    let mut pinned = vec![];
    for (i, link) in d.links.iter().enumerate() {
        q(&link.name)?;
        let click = format!("gtk-launch '{}'", link.app.replace('\'', "'\\''"));
        let id = if link.icon.is_empty() { format!("custom/link{i}") } else { format!("image#link{i}") };
        let text = link.name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('{', "{{").replace('}', "}}");
        out.insert(id.clone(), if link.icon.is_empty() {
            json!({ "format": text, "tooltip": false, "on-click": click })
        } else {
            json!({ "path": link.icon, "size": 18, "tooltip": false, "on-click": click })
        });
        pinned.push(id);
    }
    if !pinned.is_empty() {
        out.insert("group/links".into(), json!({ "modules": pinned }));
    }
    for (area, modules) in &d.bar {
        if area.starts_with("group/") {
            if modules.iter().any(|m| m.starts_with("group/")) {
                return Err("A group can't be inside another group.".into());
            }
            if !(area == "group/system" && d.on("bar_fold")) {
                out.insert(area.clone(), json!({ "modules": if area == "group/tools" { [vec!["custom/tools".to_owned()], modules.clone()].concat() } else { modules.clone() } }));
            }
        } else {
            out.insert(area.clone(), json!(modules));
        }
    }
    Ok(serde_json::to_string_pretty(&Value::Object(out)).unwrap() + "\n")
}

pub fn waybar_css(d: &Data) -> Res<String> {
    let mut out = vec!["/* Written by Desktop Studio. */".to_owned()];
    let (name, pieces) = style(d);
    if name != "bar" {
        out.push(format!("@import \"styles/{name}.css\";"));
    }
    if d.any(&["bar_font", "bar_font_size"]) {
        out.push(format!("* {{\n    font-family: {}, \"JetBrainsMono Nerd Font\", sans-serif;\n    font-size: {}px;\n}}", q(d.get("bar_font"))?, d.number("bar_font_size")?));
    }
    if d.any(&["bar_opacity"]) {
        out.push(format!("@define-color bar_fill alpha(@base, {});", d.percent("bar_opacity")?));
    }
    if d.any(&["bar_radius", "bar_floating"]) {
        let what = if pieces { "window#waybar .modules-left, window#waybar .modules-center, window#waybar .modules-right" } else { "window#waybar" };
        out.push(format!("{what} {{ border-radius: {}px; }}", if d.on("bar_floating") { d.number("bar_radius")? } else { 0 }));
    }
    if d.get("ws_style") == "dots" {
        out.push(
            "#workspaces { margin: 0 6px; }\n\
             #workspaces button { min-width: 8px; min-height: 8px; padding: 0; margin: 14px 4px; border-radius: 4px; background: @overlay; }\n\
             #workspaces button.empty { background: @surface; }\n#workspaces button.active { background: @subtext; }\n\
             #workspaces button.focused { padding: 0 10px; background: @accent; }\n#workspaces button.urgent { background: @red; }"
                .into(),
        );
    }
    Ok(out.join("\n") + "\n")
}

pub fn rofi(d: &Data) -> Res<String> {
    let mut out = vec!["// Written by Desktop Studio.".to_owned()];
    let mut config = vec![];
    if d.any(&["rofi_icons"]) {
        config.push(format!("show-icons: {};", d.on("rofi_icons")));
    }
    if d.any(&["rofi_matching"]) {
        config.push(format!("matching: {};", q(d.get("rofi_matching"))?));
    }
    if !config.is_empty() {
        out.push(format!("configuration {{ {} }}", config.join(" ")));
    }
    let mut window = vec![];
    if d.get("rofi_position") == "top" {
        window.push("location: north; anchor: north; y-offset: 12%;".to_owned());
    }
    if d.any(&["rofi_width"]) {
        window.push(format!("width: {}px;", d.number("rofi_width")?));
    }
    if d.any(&["rofi_radius"]) {
        window.push(format!("border-radius: {}px;", d.number("rofi_radius")?));
    }
    if !window.is_empty() {
        out.push(format!("window {{ {} }}", window.join(" ")));
    }
    if d.any(&["rofi_lines", "rofi_columns"]) {
        out.push(format!("listview {{ lines: {}; columns: {}; }}", d.number("rofi_lines")?, d.number("rofi_columns")?));
    }
    if d.any(&["rofi_font", "rofi_font_size"]) {
        let (name, size) = (d.get("rofi_font").trim(), d.number("rofi_font_size")?);
        out.push(format!("* {{ font: {}; }}\nprompt {{ font: {}; }}", q(&format!("{name} {size}"))?, q(&format!("{name} Bold {size}"))?));
    }
    if d.any(&["rofi_icon_size"]) {
        out.push(format!("element-icon {{ size: {}px; }}", d.number("rofi_icon_size")?));
    }
    if d.any(&["rofi_placeholder"]) {
        out.push(format!("entry {{ placeholder: {}; }}", q(d.get("rofi_placeholder"))?));
    }
    if !d.on("rofi_tabs") {
        out.push("mainbox { children: [ inputbar, message, listview ]; }".into());
    }
    Ok(out.join("\n") + "\n")
}

pub fn swayidle(d: &Data) -> Res<String> {
    let mut rows = vec![];
    for (key, action) in [
        ("lock_after", "'~/.config/niri-arch/bin/nr-lock'"),
        ("screen_off_after", "'niri msg action power-off-monitors' resume 'niri msg action power-on-monitors'"),
        ("sleep_after", "'systemctl suspend'"),
    ] {
        let minutes = d.number(key)?;
        if minutes > 0 {
            rows.push(format!("timeout {} {action}", minutes * 60));
        }
    }
    if d.on("lock_on_sleep") {
        rows.push("before-sleep '~/.config/niri-arch/bin/nr-lock'".into());
    }
    rows.push("lock '~/.config/niri-arch/bin/nr-lock'".into());
    // The way out if the password isn't taken: loginctl unlock-session, from another terminal
    rows.push("unlock 'pkill -USR1 -x \"desktop-lock|swaylock\"'".into());
    Ok(rows.join("\n") + "\n")
}

fn clock_time(text: &str) -> Res<String> {
    let parsed = text.trim().split_once(':').and_then(|(h, m)| Some((h.parse::<u32>().ok()?, m.parse::<u32>().ok().filter(|_| m.len() == 2)?)));
    match parsed {
        Some((h, m)) if h < 24 && m < 60 => Ok(format!("{h:02}:{m:02}")),
        _ => Err(format!("“{text}” isn't a time. Write it like 20:00.")),
    }
}

/// Without a slash at the end
fn shot_folder(d: &Data) -> Res<String> {
    let folder = d.get("shot_folder").trim().trim_end_matches('/');
    if !folder.starts_with("~/") && !folder.starts_with('/') || folder.chars().any(char::is_control) {
        return Err("The folder for screenshots must start with ~/ or /.".into());
    }
    Ok(folder.into())
}

pub fn rofi_alpha(d: &Data) -> Res<String> {
    Ok(format!("{:02x}", (d.number("rofi_opacity")? as f64 * 2.55).round() as u8))
}

/// Values for nr-theme's templates and for nr-session.
pub fn env(d: &Data) -> Res<String> {
    let rows = [
        ("rofi_alpha", rofi_alpha(d)?),
        ("noti_anchor", d.get("noti_position").replace(' ', "-")),
        ("noti_timeout", (d.number("noti_timeout")? * 1000).to_string()),
        ("noti_max", d.number("noti_max")?.to_string()),
        ("noti_width", d.number("noti_width")?.to_string()),
        ("noti_font_size", d.number("noti_font_size")?.to_string()),
        ("noti_radius", d.number("noti_radius")?.to_string()),
        ("night_light", d.get("night_light").into()),
        ("night_temp", d.number("night_temp")?.to_string()),
        ("night_start", clock_time(d.get("night_start"))?),
        ("night_end", clock_time(d.get("night_end"))?),
        ("clip_history", d.get("clip_history").into()),
        ("release_check", d.get("release_check").into()),
        ("shot_click", d.get("shot_click").replace(' ', "-")),
        ("shot_pointer", d.get("shot_pointer").into()),
        ("shot_folder", shot_folder(d)?),
        ("dock", match d.get("dock") { "off" => "off", "always" => "always", _ => "hide" }.into()),
        ("ocr_lang", {
            let lang = d.get("ocr_lang").trim();
            if lang.is_empty() || !lang.split('+').all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) {
                return Err("Write the language of the text like eng or eng+hin.".into());
            }
            lang.into()
        }),
        ("ov_wall", match d.get("ov_wall") { "sharp wallpaper" => "sharp", _ => "blur" }.into()),
        ("ov_blur", d.number("ov_blur")?.to_string()),
        ("ov_dim", d.number("ov_dim")?.to_string()),
        ("bar_show", if d.get("bar_show") == "always" { "always" } else { "overview" }.into()),
        ("wall_every", match d.get("wall_every").split_once(' ') { Some((n, "minutes")) => n.parse::<i64>().unwrap_or(0), Some((n, _)) => n.parse::<i64>().unwrap_or(0) * 60, None => 0 }.to_string()),
    ];
    Ok(rows.iter().map(|(k, v)| format!("{k}={v}\n")).collect())
}

pub fn kitty(d: &Data) -> Res<String> {
    q(d.get("term_font"))?; // one line only
    Ok(format!(
        "# Written by Desktop Studio. Put your own settings in local.conf.\nfont_family {}\nfont_size {}\nbackground_opacity {}\nwindow_padding_width {}\ncursor_shape {}\nscrollback_lines {}\n",
        d.get("term_font"), d.number("term_font_size")?, d.percent("term_opacity")?, d.number("term_padding")?, d.get("term_cursor"), d.number("term_scrollback")?
    ))
}

pub fn files(d: &Data) -> Res<Vec<(&'static str, String)>> {
    Ok(vec![
        ("niri/studio.kdl", niri(d)?),
        ("waybar/studio.jsonc", waybar_json(d)?),
        ("waybar/studio.css", waybar_css(d)?),
        ("rofi/studio.rasi", rofi(d)?),
        ("swayidle/config", swayidle(d)?),
        ("niri-arch/studio.env", env(d)?),
        ("kitty/studio.conf", kitty(d)?),
    ])
}

// ---------- loading, saving and undo ----------
fn store() -> PathBuf {
    root().join("studio.json")
}
fn history_file() -> PathBuf {
    state_dir().join("niri-arch/studio-undo.json")
}
pub fn load() -> Data {
    fs::read_to_string(store()).ok().and_then(|t| serde_json::from_str::<Data>(&t).ok()).unwrap_or_default().clean()
}
fn history() -> Vec<Data> {
    fs::read_to_string(history_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
pub fn can_undo() -> bool {
    !history().is_empty()
}

/// Replace a file in one step, so nothing ever reads half of it.
pub fn write(path: &Path, text: &str) -> Res<()> {
    let problem = |e: std::io::Error| format!("{} couldn't be written: {e}", path.display());
    let path = fs::canonicalize(path).unwrap_or(path.to_owned()); // keeps symlinked dotfiles intact
    let folder = path.parent().ok_or("No folder")?;
    fs::create_dir_all(folder).map_err(problem)?;
    let temp = folder.join(format!(".studio-{}", std::process::id()));
    fs::write(&temp, text).and_then(|_| fs::rename(&temp, &path)).map_err(|e| {
        let _ = fs::remove_file(&temp);
        problem(e)
    })
}

/// A private folder that is deleted again when it goes out of scope.
pub struct TempFolder(pub PathBuf);
impl TempFolder {
    pub fn new() -> Res<Self> {
        use std::os::unix::fs::DirBuilderExt;
        let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or(std::env::temp_dir());
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let path = base.join(format!("studio-{}-{stamp}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&path).map_err(|e| e.to_string())?;
        Ok(TempFolder(path))
    }
}
impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
pub fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else if entry.path().is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Let niri itself judge the result, on a copy of the config.
pub fn check_niri(text: &str) -> Res<()> {
    let from = config_dir().join("niri");
    if !system::have("niri") || !from.join("config.kdl").is_file() {
        return Ok(());
    }
    let temp = TempFolder::new()?;
    let copy = temp.0.join("niri");
    copy_folder(&from, &copy).and_then(|_| fs::write(copy.join("studio.kdl"), text)).map_err(|e| e.to_string())?;
    run(&["niri", "validate", "-c", &copy.join("config.kdl").to_string_lossy()]).map(|_| ()).map_err(|error| {
        let clean = Regex::new(r"\x1b\[[0-9;]*m").unwrap().replace_all(&error, "").replace(&*temp.0.to_string_lossy(), "~/.config");
        format!("niri doesn't accept these settings, so nothing was saved.\n\n{}", clean.trim())
    })
}

/// Check, write and reload. Changes nothing if a setting is wrong.
pub fn apply(data: &Data, remember: bool) -> Res<()> {
    let made = files(data)?;
    check_niri(&made[0].1)?;
    if remember {
        let mut old = history();
        old.push(load());
        let skip = old.len().saturating_sub(20);
        write(&history_file(), &serde_json::to_string(&old[skip..]).unwrap())?;
    }
    write(&store(), &(serde_json::to_string_pretty(data).unwrap() + "\n"))?;
    let mut changed = BTreeSet::new();
    for (name, text) in &made {
        let path = config_dir().join(name);
        if fs::read_to_string(&path).ok().as_ref() != Some(text) {
            write(&path, text)?;
            changed.insert(*name);
        }
    }

    // Reload what runs. niri watches its own files.
    let user = uid().to_string();
    let signal = |sig: &str, name: &str| drop(quiet(&["pkill", sig, "-x", "-u", &user, name]));
    let tool = |name: &str| root().join("bin").join(name).to_string_lossy().into_owned();
    let inside = std::env::var_os("NIRI_SOCKET").is_some();
    if changed.contains("niri-arch/studio.env") {
        if inside {
            quiet(&[tool("nr-wallpaper").as_str(), "backdrop"]); // only works if something changed for it
        }
        if state_dir().join("niri-arch/theme").is_file() {
            quiet(&[tool("nr-theme").as_str(), "reload"]); // reloads Waybar and kitty too
        }
        if inside {
            quiet(&[tool("nr-session")]);
        }
    } else {
        if changed.iter().any(|n| n.starts_with("waybar/")) {
            start(&[tool("nr-bar").as_str(), "refresh"])?;
        }
        if changed.contains("kitty/studio.conf") {
            signal("-USR1", "kitty");
        }
    }
    if changed.contains("swayidle/config") && inside {
        signal("-TERM", "swayidle");
        start(&["swayidle", "-w"])?;
    }
    if data.any(&["cursor_theme", "cursor_size"]) {
        quiet(&["gsettings", "set", system::FACE, "cursor-theme", data.get("cursor_theme")]);
        quiet(&["gsettings", "set", system::FACE, "cursor-size", data.get("cursor_size")]);
    }
    Ok(())
}

/// Change one setting and apply it, for scripts and shortcuts.
pub fn set_one(key: &str, value: &str) -> Res<()> {
    let s = SCHEMA.iter().find(|s| s.key == key).ok_or(format!("There is no setting “{key}”."))?;
    let fine = match s.kind {
        Bool => ["true", "false"].contains(&value),
        Int(low, high) => value.parse::<i64>().is_ok_and(|n| (low..=high).contains(&n)),
        Choice(all) => all.contains(&value),
        Style => styles().iter().any(|x| x.0 == value),
        Text | Font | Cursor => true,
    };
    if !fine {
        return Err(format!("“{value}” isn't possible for “{}”.", s.label));
    }
    let mut data = load();
    data.set(key, value);
    apply(&data, true)
}

pub fn undo() -> Res<()> {
    let mut old = history();
    let last = old.pop().ok_or("There is nothing to undo.")?;
    apply(&last.clean(), false)?;
    write(&history_file(), &serde_json::to_string(&old).unwrap())
}

// ---------- facts about the desktop ----------
#[derive(Clone, PartialEq, Debug)]
pub struct Monitor {
    pub name: String,
    pub title: String,
    pub modes: Vec<String>,
    /// x, y, scale
    pub now: Option<(i64, i64, f64)>,
    pub vrr: bool,
}
pub fn monitors() -> Vec<Monitor> {
    let all: Value = serde_json::from_str(&quiet(&["niri", "msg", "--json", "outputs"])).unwrap_or_default();
    let mut out = vec![];
    for (name, o) in all.as_object().into_iter().flatten() {
        let title: Vec<&str> = ["make", "model"].iter().filter_map(|k| o[k].as_str()).filter(|t| *t != "Unknown").collect();
        let mut modes: Vec<String> = vec![];
        for m in o["modes"].as_array().into_iter().flatten() {
            let text = format!("{}x{}@{:.3}", m["width"], m["height"], m["refresh_rate"].as_f64().unwrap_or(0.0) / 1000.0);
            if !modes.contains(&text) {
                modes.push(text);
            }
        }
        let l = &o["logical"];
        let now = l["x"].as_i64().map(|x| (x, l["y"].as_i64().unwrap_or(0), l["scale"].as_f64().unwrap_or(1.0)));
        out.push(Monitor { name: name.clone(), title: title.join(" "), modes, now, vrr: o["vrr_supported"] == true });
    }
    out
}

pub fn focus_window(app_id: &str) {
    let all: Value = serde_json::from_str(&quiet(&["niri", "msg", "--json", "windows"])).unwrap_or_default();
    if let Some(w) = all.as_array().into_iter().flatten().find(|w| w["app_id"] == app_id) {
        quiet(&["niri", "msg", "action", "focus-window", "--id", &w["id"].to_string()]);
    }
}

pub fn cursor_themes() -> Vec<String> {
    let mut out = BTreeSet::from(["Adwaita".to_owned()]);
    for base in [PathBuf::from("/usr/share/icons"), system::data_home().join("icons"), system::home().join(".icons")] {
        for entry in fs::read_dir(base).into_iter().flatten().flatten() {
            if entry.path().join("cursors").is_dir() {
                out.insert(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    out.into_iter().collect()
}

/// (action, keys) from binds.kdl, for reference
/// Everything niri can do on a shortcut: (command, description)
pub fn niri_actions() -> Vec<(String, String)> {
    let help = quiet(&["niri", "msg", "action", "--help"]);
    let mut out: Vec<(String, String)> = help.lines().skip_while(|l| !l.starts_with("Commands:")).skip(1).take_while(|l| !l.trim().is_empty())
        .filter_map(|l| l.trim().split_once("  ")).filter(|a| a.0 != "help").map(|(name, text)| (name.to_owned(), format!("{} ({name})", text.trim()))).collect();
    out.sort_by_key(|a| a.1.to_lowercase());
    out
}
/// (app ID, name) of the windows that are open now
pub fn open_windows() -> Vec<(String, String)> {
    let all: Value = serde_json::from_str(&quiet(&["niri", "msg", "--json", "windows"])).unwrap_or_default();
    let mut out: Vec<(String, String)> = all.as_array().into_iter().flatten().filter_map(|w| Some(w["app_id"].as_str()?.to_owned())).filter(|a| !a.is_empty()).map(|a| (a.clone(), a)).collect();
    out.sort();
    out.dedup();
    out
}
/// The same for bars, menus and other panels
pub fn open_panels() -> Vec<(String, String)> {
    let all: Value = serde_json::from_str(&quiet(&["niri", "msg", "--json", "layers"])).unwrap_or_default();
    let mut out: Vec<(String, String)> = all.as_array().into_iter().flatten().filter_map(|l| l["namespace"].as_str()).filter(|n| !n.is_empty()).map(|n| (n.to_owned(), n.to_owned())).collect();
    out.sort();
    out.dedup();
    out
}
pub fn shipped_binds() -> Vec<(String, String)> {
    let text = fs::read_to_string(config_dir().join("niri/binds.kdl")).unwrap_or_default();
    let title = Regex::new(r#"hotkey-overlay-title="([^"]*)""#).unwrap();
    text.lines()
        .filter(|l| l.starts_with("    ") && !l.contains("hotkey-overlay-title=null") && !l.trim_start().starts_with("//"))
        .filter_map(|l| {
            let (keys, rest) = l.trim().split_once(' ')?;
            let action = rest.split_once('{')?.1.trim().trim_end_matches(['}', ' ', ';']);
            let name = title.captures(rest).map(|c| c[1].to_owned()).unwrap_or_else(|| {
                let plain = action.trim_start_matches("spawn ").replace("~/.config/niri-arch/bin/", "").replace("~/.local/bin/", "").replace('"', "").replace('-', " ");
                let mut chars = plain.chars();
                chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
            });
            Some((name, keys.to_owned()))
        })
        .collect()
}

// ---------- palettes ----------
pub type Palette = BTreeMap<String, String>;

pub fn read_palette(path: &Path) -> Palette {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('=')).map(|(k, v)| (k.to_owned(), v.to_owned())).collect()
}
pub fn palettes() -> BTreeMap<String, Palette> {
    let folder = fs::read_dir(root().join("palettes")).into_iter().flatten().flatten().map(|e| e.path());
    folder.filter(|p| p.extension().is_some_and(|e| e == "conf")).filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), read_palette(&p)))).collect()
}
pub fn current_palette() -> String {
    fs::read_to_string(state_dir().join("niri-arch/theme")).unwrap_or_default().trim().to_owned()
}
/// Is the desktop in light mode?
pub fn light() -> bool {
    fs::read_to_string(state_dir().join("niri-arch/mode")).is_ok_and(|t| t.trim() == "light")
}
/// The colors in use right now
pub fn active_palette() -> Palette {
    let folder = root().join("palettes");
    let file = format!("{}.conf", current_palette());
    let side = folder.join("light").join(&file);
    read_palette(&if light() && side.is_file() { side } else { folder.join(file) })
}
pub fn is_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].chars().all(|c| c.is_ascii_hexdigit())
}
/// Returns the short name the theme was saved under.
pub fn save_palette(name: &str, colors: &[(String, String)]) -> Res<String> {
    let words = Regex::new(r"[^a-z0-9]+").unwrap().replace_all(&name.to_lowercase(), "-").trim_matches('-').to_owned();
    if words.is_empty() || name.chars().any(char::is_control) {
        return Err("Give the theme a name with letters or numbers.".into());
    }
    // The prefix keeps shipped themes safe, and lets the installer keep these.
    let slug = if words.starts_with("my-") { words } else { format!("my-{words}") };
    let mut text = format!("name={name}\n");
    for (key, value) in colors {
        if !is_color(value) {
            return Err(format!("“{value}” isn't a color. Write it like #1e1e2e."));
        }
        text += &format!("{key}={value}\n");
    }
    write(&root().join(format!("palettes/{slug}.conf")), &text)?;
    Ok(slug)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(values: &[(&str, &str)]) -> Data {
        Data { values: values.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..Default::default() }
    }

    /// Other than the default, for every kind of setting.
    fn others(s: &Setting) -> Vec<String> {
        match s.kind {
            Bool => vec![if s.default == "true" { "false" } else { "true" }.into()],
            Int(low, high) => vec![low.to_string(), high.to_string()],
            Choice(all) => all.iter().map(|c| c.to_string()).collect(),
            Font => vec!["We\"ird \\ Font".into()],
            Cursor => vec!["Bibata".into()],
            Style => STYLES.iter().map(|s| s.0.into()).collect(),
            Text => vec![match s.key { "clock" => "%H:%M", "night_start" | "night_end" => "9:30", "shot_folder" => "~/My \"100%\" shots/", "layouts" => "us,in", "ocr_lang" => "eng+chi_sim", "preset_widths" | "preset_heights" => "25, 50%, 100", k if k.ends_with("_color") || k == "ring_idle" => "#a1b2c3", "pen_matrix" | "touch_matrix" => "1 0, 0 0 1.5 0", _ => "a.b, c" }.into()],
        }
    }

    #[test]
    fn niri_accepts_every_setting() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/niri");
        if !system::have("niri") || !Path::new(folder).is_dir() {
            eprintln!("skipped: niri or the config folder is missing");
            return;
        }
        let check = |d: &Data, what: &str| {
            let made = files(d).unwrap();
            let temp = TempFolder::new().unwrap();
            copy_folder(Path::new(folder), &temp.0).unwrap();
            fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../testdata/colors.kdl"), temp.0.join("colors.kdl")).unwrap();
            fs::write(temp.0.join("studio.kdl"), &made[0].1).unwrap();
            if let Err(e) = run(&["niri", "validate", "-c", &temp.0.join("config.kdl").to_string_lossy()]) {
                panic!("{what}: {e}\n{}", made[0].1);
            }
            serde_json::from_str::<Value>(&made[1].1).unwrap();
        };
        let mut all = Data::default();
        let shader = TempFolder::new().unwrap();
        for what in ["open", "close", "resize"] {
            let file = shader.0.join(format!("{what}.frag"));
            fs::write(&file, format!("vec4 {what}_color(vec3 a, vec3 b) {{ return vec4(0.0); }} // \"# \"")).unwrap();
            let (look, path) = (format!("anim_{what}_look"), format!("anim_{what}_file"));
            check(&with(&[(&look, "own file"), (&path, &file.to_string_lossy())]), what);
            assert!(niri(&with(&[(&look, "own file"), (&path, "/etc/hostname")])).is_err() && niri(&with(&[(&look, "own file")])).is_err());
        }
        for s in SCHEMA {
            for value in others(s).into_iter().filter(|v| v != "own file") {
                let first = [("ring2_color", "ring_color"), ("idle2_color", "ring_idle")].iter().find(|x| x.0 == s.key);
                if let Some((_, first)) = first {
                    assert!(niri(&with(&[(s.key, &value)])).is_err());
                    check(&with(&[(s.key, &value), (first, "#000000"), ("border", "3")]), s.key);
                    all.values.insert(s.key.into(), value);
                    continue;
                }
                check(&with(&[(s.key, &value)]), &format!("{}={value}", s.key));
                all.values.insert(s.key.into(), value);
            }
        }
        all.outputs.insert("eDP-1".into(), Screen { mode: "1920x1080@60.000".into(), scale: "1.25".into(), transform: "90".into(), position: Some((-100, 0)), vrr: true, vrr_always: true, off: true, focus: true, custom: "1920x1080@75".into(), gaps: "4".into(), width: "full".into(), center: "always".into(), backdrop: "#112233".into(), corners: "off".into(), ..Default::default() });
        all.outputs.insert("DP-9".into(), Screen { modeline: "173.00 1920 2048 2248 2576 1080 1083 1088 1120 -hsync +vsync".into(), corners: "top-right; bottom-left".into(), ..Default::default() });
        use compositor::{BlurApp, Panel, Rule, Space, HIDE, ONLY, OPEN, PLACES, THROUGH};
        all.env = vec![("MY_VAR".into(), "a \"b\"".into()), ("GONE".into(), String::new())];
        all.spaces = vec![Space { name: "web \"1\"".into(), monitor: "DP-1".into() }, Space { name: "chat".into(), ..Default::default() }];
        let full = |i: usize, yes: &str| Rule {
            app: "org.a+b".into(), title: "x (y)".into(), open: OPEN[i % OPEN.len()].0.into(), place: PLACES[i % PLACES.len()].0.into(), hide: HIDE[i % HIDE.len()].0.into(),
            focus: yes.into(), blur: yes.into(), shadow: yes.into(), outline: yes.into(), tabs: yes.into(), vrr: yes.into(), workspace: "chat".into(), monitor: "DP-1".into(),
            width: "60".into(), height: "50".into(), min_width: "100".into(), max_width: "900".into(), min_height: "100".into(), max_height: "900".into(), opacity: "90".into(), radius: "4".into(), scroll: "150".into(),
            not_title: "y".into(), only: ONLY[i % ONLY.len()].0.into(), through: THROUGH[i % 3].0.into(), grain: "5".into(), color: "150".into(), clip: yes.into(), square: yes.into(), sway: yes.into(),
        };
        let panel = |yes: &str, i: usize| Panel { name: "my.bar".into(), opacity: "50".into(), radius: "3".into(), blur: yes.into(), through: THROUGH[i].0.into(), shadow: yes.into(), backdrop: yes.into(), sway: yes.into(), hide: HIDE[i].0.into() };
        all.panels = vec![panel("yes", 0), panel("no", 1), panel("", 2)];
        all.blur_apps = vec![BlurApp { app: "org.a+b".into(), all: true, ..Default::default() }, BlurApp { app: "firefox".into(), opacity: 500, ..Default::default() }];
        all.rules = (0..16).map(|i| full(i, if i % 2 == 0 { "yes" } else { "no" })).collect();
        all.rules.push(Rule { app: "only".into(), ..Default::default() });
        check(&Data { rules: all.rules.clone(), spaces: all.spaces.clone(), env: all.env.clone(), panels: all.panels.clone(), blur_apps: all.blur_apps.clone(), ..Default::default() }, "rules, workspaces and variables");
        assert!(niri(&Data { panels: vec![Panel { opacity: "50".into(), ..Default::default() }], ..Default::default() }).is_err());
        all.binds = vec![("Mod+T".into(), "notify-send \"hi \\ there\"".into()), ("Mod+Shift+F5".into(), "x".into())];
        all.startup = vec!["a 'b'".into()];
        check(&all, "everything at once");
    }

    #[test]
    fn bad_input_is_refused() {
        for (keys, command) in [("bad key!", "x"), ("Mod+G", ""), ("", "x")] {
            assert!(niri(&Data { binds: vec![(keys.into(), command.into())], ..Default::default() }).is_err());
        }
        let twice = vec![("Mod+G".to_owned(), "a".to_owned()), ("mod+g".into(), "b".into())];
        assert!(niri(&Data { binds: twice, ..Default::default() }).is_err());
        assert!(niri(&Data { startup: vec!["a\nbinds {}".into()], ..Default::default() }).is_err());
        for clock in ["%Q", "%", "{}", "plain", "%H {x}"] {
            assert!(waybar_json(&with(&[("clock", clock)])).is_err(), "{clock}");
        }
        for time in ["25:00", "7", "20:5", "20:00\nx=1", ""] {
            assert!(env(&with(&[("night_start", time)])).is_err(), "{time}");
        }
        use compositor::{Rule, Space};
        let rule = |r: Rule| niri(&Data { rules: vec![r], ..Default::default() });
        assert!(rule(Rule { open: "floating".into(), ..Default::default() }).is_err() && rule(Rule { app: "a".into(), opacity: "300".into(), ..Default::default() }).is_err());
        assert!(rule(Rule { app: "a\nb".into(), ..Default::default() }).is_err() && rule(Rule { app: "a".into(), width: "x".into(), ..Default::default() }).is_err());
        let space = |n: &str| Space { name: n.into(), ..Default::default() };
        assert!(niri(&Data { spaces: vec![space("a"), space("A ")], ..Default::default() }).is_err());
        assert!(niri(&Data { env: vec![("a b".into(), "x".into())], ..Default::default() }).is_err());
        for (key, value) in [("preset_widths", "0"), ("preset_widths", ""), ("preset_heights", "a"), ("ring_color", "red")] {
            assert!(niri(&with(&[(key, value)])).is_err(), "{key}={value}");
        }
        for folder in ["", "x", "../x", "/a\nb"] {
            assert!(env(&with(&[("shot_folder", folder)])).is_err(), "{folder:?}");
        }
        for lang in ["", "eng+", "-l x", "eng;rm"] {
            assert!(env(&with(&[("ocr_lang", lang)])).is_err(), "{lang:?}");
        }
        assert!(kitty(&with(&[("term_font", "a\nallow_remote_control yes")])).is_err());
    }

    #[test]
    fn defaults_match_the_shipped_files() {
        let folder = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../config"));
        if folder.is_dir() {
            for (name, text) in files(&Data::default()).unwrap() {
                if !name.starts_with("waybar") && !name.starts_with("rofi") {
                    assert_eq!(fs::read_to_string(folder.join(name)).unwrap(), text, "{name}");
                }
            }
        }
    }

    #[test]
    fn the_bar() {
        let folder = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/waybar"));
        if folder.is_dir() {
            for s in &STYLES[1..] {
                assert!(folder.join(format!("styles/{}.css", s.0)).is_file(), "{}", s.0);
            }
            // Every module and default must exist in the shipped file
            let text: String = fs::read_to_string(folder.join("bar.jsonc")).unwrap().lines().filter(|l| !l.trim_start().starts_with("//")).map(|l| format!("{l}\n")).collect();
            let shipped: Value = serde_json::from_str(&text).unwrap();
            for (name, _) in MODULES {
                assert!(shipped.get(name).is_some(), "{name}");
            }
            for (area, _, modules) in AREAS {
                let mut list = if area.starts_with("group/") { shipped[area]["modules"].clone() } else { shipped[area].clone() };
                if *area == "group/tools" {
                    list.as_array_mut().unwrap().remove(0); // the handle
                }
                assert_eq!(list, json!(modules), "{area}");
            }
        }
        for (name, areas) in LAYOUTS {
            let known = areas.iter().all(|(a, list)| AREAS[..3].iter().any(|x| x.0 == *a) && list.iter().all(|m| MODULES.iter().any(|x| x.0 == *m)));
            let mut d = Data::default();
            d.use_layout(&(name, areas));
            let mut all: Vec<String> = AREAS[..3].iter().flat_map(|a| d.area(a.0)).collect();
            let count = all.len();
            all.sort();
            all.dedup();
            assert!(known && all.len() == count, "{name}: a module is unknown or there twice");
        }
        let link = |name: &str, icon: &str| Link { name: name.into(), app: "it's.desktop".into(), icon: icon.into() };
        let d = Data { links: vec![link("A&B {x}", ""), link("C", "/c.svg")], ..Default::default() };
        let v: Value = serde_json::from_str(&waybar_json(&d).unwrap()).unwrap();
        assert_eq!((v["custom/link0"]["format"].as_str(), v["image#link1"]["on-click"].as_str()), (Some("A&amp;B {{x}}"), Some("gtk-launch 'it'\\''s.desktop'")));
        assert_eq!(v["group/links"]["modules"], json!(["custom/link0", "image#link1"]));
        let mut d = with(&[("bar_fold", "true"), ("bar_style", "../../x"), ("wall_every", "3 hours")]);
        d.set_area("group/system", vec!["cpu".into()]);
        let v: Value = serde_json::from_str(&waybar_json(&d).unwrap()).unwrap();
        assert_eq!(v["group/system"]["modules"], json!(["custom/system", "cpu"]));
        assert!(!waybar_css(&d).unwrap().contains("import") && env(&d).unwrap().contains("wall_every=180\n"));
        assert!(Data::default().shows("battery") && !Data::default().shows("wlr/taskbar") && set_one("bar_style", "nope").is_err() && set_one("gaps", "900").is_err());
    }

    #[test]
    fn old_saves_still_load() {
        let text = r#"{"values":{"gaps":"18","gone":"1","tap":"false"},"bar":{"modules-left":["clock","nope"]},"outputs":{"eDP-1":{"mode":"1x1@60.000","position":[-1,2],"vrr":true}},"binds":[["Mod+G","gimp"]],"startup":["x"]}"#;
        let data = serde_json::from_str::<Data>(text).unwrap().clean();
        assert_eq!((data.get("gaps"), data.get("tp_tap"), data.values.len()), ("18", "false", 2));
        assert_eq!(data.bar["modules-left"], ["clock"]);
        assert_eq!(data.outputs["eDP-1"].position, Some((-1, 2)));
        assert_eq!(data.binds[0].1, "gimp");
    }
}
