"""The Desktop Studio window."""
import copy
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

from PySide6.QtCore import QSize, Qt, QTimer
from PySide6.QtWidgets import (
    QApplication, QCheckBox, QFileDialog, QGridLayout, QHBoxLayout, QLabel, QLineEdit, QListWidget, QListWidgetItem, QMenu, QMessageBox,
    QPushButton, QVBoxLayout, QWidget)

import deskcore as core
import ui
from ui import ColorField, rounded

HINTS = {
    "Waybar": "Changes to the bar show as soon as you save.",
    "Rofi": "Preview opens the launcher with your unsaved changes.",
    "Input": "Settings in ~/.config/niri/local.kdl win over these.",
}
COLOR_NAMES = {"base": "Background", "mantle": "Darker background", "surface": "Raised surface", "overlay": "Faint text", "text": "Text",
               "subtext": "Secondary text", "accent": "Accent", "accent2": "Second accent", "red": "Red", "orange": "Orange", "yellow": "Yellow",
               "green": "Green", "cyan": "Cyan", "blue": "Blue"}


class ModuleList(QListWidget):
    """One area of the bar. Modules are dragged between lists."""
    def __init__(self, modules, changed):
        super().__init__(objectName="modules")
        self.setDragDropMode(QListWidget.DragDrop)
        self.setDefaultDropAction(Qt.MoveAction)
        self.setSelectionMode(QListWidget.SingleSelection)
        self.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.setTextElideMode(Qt.ElideRight)
        self.fill(modules)
        self.model().rowsInserted.connect(lambda *_: QTimer.singleShot(0, changed))
        self.model().rowsRemoved.connect(lambda *_: QTimer.singleShot(0, changed))
        self.removed = changed

    def fill(self, modules):
        for module in modules:
            item = QListWidgetItem(core.MODULES[module])
            item.setData(Qt.UserRole, module)
            self.addItem(item)

    def modules(self):
        return [self.item(i).data(Qt.UserRole) for i in range(self.count())]

    def keyPressEvent(self, event):
        row = self.currentRow()
        if event.key() in (Qt.Key_Delete, Qt.Key_Backspace) and row >= 0:
            self.takeItem(row)
        elif event.modifiers() & Qt.AltModifier and event.key() in (Qt.Key_Up, Qt.Key_Down) and row >= 0:
            to = max(0, min(self.count() - 1, row + (1 if event.key() == Qt.Key_Down else -1)))
            item = self.takeItem(row)
            self.insertItem(to, item)
            self.setCurrentRow(to)
        else:
            super().keyPressEvent(event)


class Window(ui.StudioWindow):
    TITLE = "Desktop Studio"
    PAGES = ["Colors", "Windows", "Effects", "Input", "Monitors", "Shortcuts", "Session", "Waybar", "Bar modules", "Rofi"]

    def __init__(self):
        super().__init__()
        login = QPushButton("Login screen…", objectName="flat", clicked=self.open_login)
        login.setToolTip("Open SDDM Studio")
        login.setVisible(bool(shutil.which("sddm-studio")))
        self.side_column.addWidget(login)
        self.preview_button.setText("Preview Rofi")
        self.nav.currentRowChanged.connect(lambda _: self.refresh())
        self.load()

    def choices(self, kind):
        return {"cursor": ("", core.cursor_themes)}.get(kind)

    def load(self, page=0):
        self.saved = core.load()
        self.data = copy.deepcopy(self.saved)
        self.screens = core.outputs()
        self.rebuild(page)

    def rebuild(self, page=None, scroll=0):
        page = self.nav.currentRow() if page is None else page
        while self.stack.count():
            old = self.stack.widget(0)
            self.stack.removeWidget(old)
            old.deleteLater()
        special = {"Colors": self.colors_page, "Monitors": self.monitors_page, "Shortcuts": self.shortcuts_page, "Bar modules": self.modules_page}
        for name in self.PAGES:
            self.stack.addWidget(special[name]() if name in special else self.settings_page(name))
        self.nav.setCurrentRow(page)
        self.stack.setCurrentIndex(page)
        if scroll:
            QApplication.processEvents()
            self.stack.currentWidget().verticalScrollBar().setValue(scroll)
        self.refresh()

    def rebuild_here(self):
        self.rebuild(scroll=self.stack.currentWidget().verticalScrollBar().value())

    def dirty(self):
        return self.data != self.saved

    def refresh(self):
        if not hasattr(self, "data"):
            return
        self.save_button.setEnabled(self.dirty())
        self.undo_button.setEnabled(bool(core.undo_history()))
        self.preview_button.setVisible(self.nav.currentItem() is not None and self.nav.currentItem().text() == "Rofi")
        self.status.setText("Unsaved changes" if self.dirty() else "")

    # ---------- plain settings ----------
    def set_value(self, key, value):
        if value == core.DEFAULT[key]:
            self.data["values"].pop(key, None)
        else:
            self.data["values"][key] = value
        self.refresh()

    def settings_page(self, name):
        area, column = self.page(name, HINTS.get(name, ""))
        heading = None
        for page, group, key, kind, default, label, hint, low, high in core.SCHEMA:
            if page != name:
                continue
            if group != heading:
                column.addWidget(QLabel(group, objectName="heading"))
                heading = group
            changed = key in self.data["values"]
            control = self.control(kind, self.data["values"].get(key, default), lambda value, k=key: self.set_value(k, value), low, high)
            reset = (lambda _=False, k=key: (self.data["values"].pop(k, None), self.rebuild_here())) if changed else None
            column.addWidget(self.row(label, control, hint, reset=reset))
        if name == "Session":
            self.startup_rows(column)
        column.addStretch(1)
        return area

    def startup_rows(self, column):
        column.addWidget(QLabel("Start with the desktop", objectName="heading"))
        for number, command in enumerate(self.data["startup"]):
            edit = QLineEdit(command)
            edit.setMinimumWidth(420)
            edit.setPlaceholderText("Command, for example: discord --start-minimized")
            edit.textChanged.connect(lambda text, n=number: self.set_item(self.data["startup"], n, text))
            column.addWidget(self.row(f"Command {number + 1}", edit, reset=lambda _=False, n=number: self.drop(self.data["startup"], n), reset_text="Remove"))
        column.addWidget(QPushButton("Add command", clicked=lambda: (self.data["startup"].append(""), self.rebuild_here())), 0, Qt.AlignLeft)

    def set_item(self, rows, number, value):
        rows[number] = value
        self.refresh()

    def drop(self, rows, number):
        del rows[number]
        self.rebuild_here()

    # ---------- colors and wallpaper ----------
    def colors_page(self):
        area, column = self.page("Colors", "Themes and wallpapers apply right away to niri, Waybar, Rofi, notifications, kitty and the lock screen.")
        column.addWidget(QLabel("Theme", objectName="heading"))
        now, palettes = core.current_palette(), core.palettes()
        cards = self.cards()
        for slug, colors in palettes.items():
            picture = core.ROOT / f"wallpapers/{slug}.jpg"
            item = self.card(cards, colors.get("name", slug), picture if picture.is_file() else None, slug, self.swatches(colors))
            if slug == now:
                cards.setCurrentItem(item)
        cards.itemClicked.connect(lambda item: self.pick_theme(item.data(Qt.UserRole)))
        column.addWidget(cards)

        column.addWidget(QLabel("Wallpaper", objectName="heading"))
        walls = self.cards()
        try:
            wall = (core.STATE / "wallpaper").resolve(strict=True)
        except OSError:
            wall = None
        mine = Path.home() / "Pictures/Wallpapers"
        found = [p for f in (mine, core.ROOT / "wallpapers") if f.is_dir() for p in sorted(f.iterdir()) if p.suffix.lower() in (".jpg", ".jpeg", ".png", ".webp")]
        for path in found[:60]:
            item = self.card(walls, path.stem.replace("-", " ").replace("_", " ").capitalize(), path, str(path))
            if wall and path.resolve() == wall:
                walls.setCurrentItem(item)
        walls.itemClicked.connect(lambda item: self.pick_wallpaper(item.data(Qt.UserRole)))
        column.addWidget(walls)
        column.addWidget(QPushButton("Choose another picture…", clicked=self.choose_wallpaper), 0, Qt.AlignLeft)

        colors = palettes.get(now)
        if colors:
            column.addWidget(QLabel("Make your own theme", objectName="heading"))
            own = now.startswith("my-")
            name = QLineEdit(colors.get("name", now) if own else "My theme")
            name.setMinimumWidth(240)
            column.addWidget(self.row("Name", name, "Starts from the current theme. Saving under a new name makes a copy."))
            grid = QGridLayout()
            grid.setSpacing(8)
            fields = {}
            for number, (key, label) in enumerate(COLOR_NAMES.items()):
                fields[key] = ColorField(colors.get(key, "#000000"))
                grid.addWidget(self.row(label, fields[key]), number // 2, number % 2)
            column.addLayout(grid)
            column.addWidget(QPushButton("Save and use this theme", clicked=lambda: self.save_theme(name.text().strip(), {k: f.edit.text() for k, f in fields.items()})), 0, Qt.AlignLeft)
        column.addStretch(1)
        return area

    def cards(self):
        cards = QListWidget(objectName="cards")
        cards.setViewMode(QListWidget.IconMode)
        cards.setIconSize(QSize(186, 105))
        cards.setGridSize(QSize(218, 160))
        cards.setResizeMode(QListWidget.Adjust)
        cards.setMovement(QListWidget.Static)
        cards.setMinimumHeight(330)
        return cards

    def card(self, cards, text, picture, value, colors=None):
        item = QListWidgetItem(ui.icon(rounded(picture, QSize(186, 105), colors)), text)
        item.setData(Qt.UserRole, value)
        item.setTextAlignment(Qt.AlignHCenter)
        cards.addItem(item)
        return item

    def swatches(self, colors):
        return [colors.get(k, "#000000") for k in ("base", "surface", "accent", "accent2", "red", "green", "blue")]

    def tool(self, *command):
        done = subprocess.run([str(core.BIN / command[0]), *command[1:]], capture_output=True, text=True)
        if done.returncode:
            self.problem("That didn't work", done.stderr.strip()[-600:] or "No details were given.")
        return done.returncode == 0

    def pick_theme(self, slug):
        if self.tool("nr-theme", "set", slug):
            ui.load_colors()
            QApplication.instance().setStyleSheet(ui.style_sheet())
            self.rebuild_here()

    def pick_wallpaper(self, path):
        self.tool("nr-wallpaper", "set", path)

    def choose_wallpaper(self):
        name, _ = QFileDialog.getOpenFileName(self, "Choose a wallpaper", str(Path.home() / "Pictures"), "Pictures (*.png *.jpg *.jpeg *.webp)")
        if name:
            self.pick_wallpaper(name)
            self.rebuild_here()

    def save_theme(self, name, colors):
        try:
            slug = core.save_palette(name, colors)
        except core.Invalid as error:
            return self.problem("The theme wasn't saved", str(error))
        if self.tool("nr-theme", "set", slug, "--keep-wallpaper"):
            self.pick_theme(slug)

    # ---------- monitors ----------
    def monitors_page(self):
        area, column = self.page("Monitors", "After saving you have 15 seconds to confirm, or the old settings come back.")
        if not self.screens:
            label = QLabel("No monitors to show. This page works while you're logged in to niri.")
            label.setWordWrap(True)
            column.addWidget(label)
        for name, screen in self.screens.items():
            mine = self.data["outputs"].get(name, {})
            title = " ".join(x for x in (screen.get("make"), screen.get("model")) if x and x != "Unknown")
            column.addWidget(QLabel(f"{name}  {title}".strip(), objectName="heading"))
            modes = list(dict.fromkeys(core.mode_name(m) for m in screen.get("modes") or []))
            logical = screen.get("logical") or {}
            box = self.combo(["Automatic", *modes], mine.get("mode") or "Automatic")
            box.setMinimumWidth(220)
            box.currentTextChanged.connect(lambda t, n=name: self.set_screen(n, "mode", "" if t == "Automatic" else t))
            column.addWidget(self.row("Resolution and refresh rate", box))
            scale = self.combo(["Automatic", "1", "1.25", "1.5", "1.75", "2", "2.5", "3"], str(mine.get("scale") or "Automatic"))
            scale.currentTextChanged.connect(lambda t, n=name: self.set_screen(n, "scale", "" if t == "Automatic" else t))
            column.addWidget(self.row("Scale", scale, f"Now {logical.get('scale', 1):g}" if logical else ""))
            turn = self.combo(["normal", "90", "180", "270", "flipped"], mine.get("transform") or "normal")
            turn.currentTextChanged.connect(lambda t, n=name: self.set_screen(n, "transform", "" if t == "normal" else t))
            column.addWidget(self.row("Rotation", turn))
            place = QLineEdit("%d, %d" % tuple(mine["position"]) if mine.get("position") else "")
            place.setMinimumWidth(220)
            place.setPlaceholderText("Automatic" + (f" (now {logical['x']}, {logical['y']})" if logical else ""))
            place.textChanged.connect(lambda t, n=name: self.set_place(n, t))
            column.addWidget(self.row("Position", place, "The top left corner as x, y. For example 1920, 0 puts it right of a 1920-pixel-wide monitor."))
            if screen.get("vrr_supported"):
                vrr = QCheckBox()
                vrr.setChecked(bool(mine.get("vrr")))
                vrr.toggled.connect(lambda on, n=name: self.set_screen(n, "vrr", on))
                column.addWidget(self.row("Variable refresh rate", vrr, "Turns on for windows that ask for it through a window rule."))
        column.addStretch(1)
        return area

    def set_screen(self, name, key, value):
        screen = self.data["outputs"].setdefault(name, {})
        if value:
            screen[key] = value
        else:
            screen.pop(key, None)
        if not screen:
            del self.data["outputs"][name]
        self.refresh()

    def set_place(self, name, text):
        match = re.fullmatch(r"\s*(-?\d{1,5})\s*[, ]\s*(-?\d{1,5})\s*", text)
        if match or not text.strip():
            self.set_screen(name, "position", [int(n) for n in match.groups()] if match else None)

    # ---------- shortcuts ----------
    def shortcuts_page(self):
        area, column = self.page("Shortcuts", "Your shortcuts replace built-in ones that use the same keys. Mod is the Super (Windows) key.")
        column.addWidget(QLabel("Your shortcuts", objectName="heading"))
        for number, (keys, command) in enumerate(self.data["binds"]):
            box = QWidget(objectName="plain")
            line = QHBoxLayout(box)
            line.setContentsMargins(0, 0, 0, 0)
            for slot, text, hint, width in ((0, keys, "Mod+G", 170), (1, command, "Command, for example: gimp", 340)):
                edit = QLineEdit(text)
                edit.setPlaceholderText(hint)
                edit.setAccessibleName("Command" if slot else "Keys")
                edit.setFixedWidth(width)
                edit.textChanged.connect(lambda t, n=number, s=slot: self.set_item(self.data["binds"][n], s, t))
                line.addWidget(edit)
            column.addWidget(self.row(f"{number + 1}", box, reset=lambda _=False, n=number: self.drop(self.data["binds"], n), reset_text="Remove"))
        column.addWidget(QPushButton("Add shortcut", clicked=lambda: (self.data["binds"].append(["", ""]), self.rebuild_here())), 0, Qt.AlignLeft)
        column.addWidget(QLabel("Built-in shortcuts", objectName="heading"))
        search = QLineEdit()
        search.setPlaceholderText("Search")
        column.addWidget(search)
        shown = QListWidget(objectName="plainlist")
        for keys, action in core.shipped_binds():
            shown.addItem(f"{action}    {keys}")
        shown.setMinimumHeight(320)
        search.textChanged.connect(lambda t: [shown.item(i).setHidden(t.lower() not in shown.item(i).text().lower()) for i in range(shown.count())])
        column.addWidget(shown, 1)
        return area

    # ---------- bar modules ----------
    def modules_page(self):
        area, column = self.page("Bar modules", "Drag modules to move them. With the keyboard, Alt+Up and Alt+Down reorder and Delete removes. "
                                                "The two groups are the rounded blocks; place them like any other module.")
        self.lists = {}
        grid = QGridLayout()
        grid.setSpacing(12)
        for number, (key, (title, default)) in enumerate(core.AREAS.items()):
            box = QWidget(objectName="row")
            box.setAttribute(Qt.WA_StyledBackground)
            rows = QVBoxLayout(box)
            head = QHBoxLayout()
            head.addWidget(QLabel(title), 1)
            add = QPushButton("Add", objectName="flat")
            add.setAccessibleName(f"Add to {title}")
            add.clicked.connect(lambda _=False, k=key, b=add: self.add_module(k, b))
            head.addWidget(add)
            rows.addLayout(head)
            modules = ModuleList(self.data["bar"].get(key, default), self.modules_changed)
            modules.setMinimumHeight(330 if number < 3 else 270)
            modules.setAccessibleName(title)
            rows.addWidget(modules)
            self.lists[key] = modules
            grid.addWidget(box, number // 3, number % 3)
        column.addLayout(grid)
        column.addWidget(QPushButton("Reset all modules", clicked=lambda: (self.data["bar"].clear(), self.rebuild_here())), 0, Qt.AlignLeft)
        column.addStretch(1)
        return area

    def modules_changed(self):
        try:
            now = {key: box.modules() for key, box in self.lists.items()}
        except RuntimeError:  # the page was rebuilt meanwhile
            return
        self.data["bar"] = {key: value for key, value in now.items() if value != core.AREAS[key][1]}
        self.refresh()

    def add_module(self, key, button):
        used = {m for box in self.lists.values() for m in box.modules()}
        menu = QMenu(self)
        for module, title in core.MODULES.items():
            if module not in used and not (key.startswith("group/") and module.startswith("group/")):
                menu.addAction(title, lambda m=module: self.lists[key].fill([m]))
        if menu.isEmpty():
            menu.addAction("Everything is already on the bar").setEnabled(False)
        menu.exec(button.mapToGlobal(button.rect().bottomLeft()))

    # ---------- actions ----------
    def save(self):
        if not self.dirty():
            return
        screens_changed = self.data["outputs"] != self.saved["outputs"]
        self.data["startup"] = [c for c in self.data["startup"] if c.strip()]
        self.data["binds"] = [b for b in self.data["binds"] if b[0].strip() or b[1].strip()]
        bad = [m for k in ("group/system", "group/devices") for m in self.data["bar"].get(k, []) if m.startswith("group/")]
        if bad:
            return self.problem("Not saved", "A group can't be inside another group.")
        try:
            core.apply(self.data)
        except (core.Invalid, OSError, ValueError) as error:
            return self.problem("Not saved", str(error))
        if screens_changed and not self.confirm_screens():
            core.undo()
        self.load(self.nav.currentRow())
        self.status.setText("Saved")

    def confirm_screens(self):
        box = QMessageBox(QMessageBox.Question, self.TITLE, "Keep these monitor settings?", QMessageBox.NoButton, self)
        keep = box.addButton("Keep", QMessageBox.AcceptRole)
        back = box.addButton("Go back", QMessageBox.RejectRole)
        box.setDefaultButton(back)
        left = [15]

        def tick():
            box.setInformativeText(f"Going back in {left[0]} seconds.")
            left[0] -= 1
            if left[0] < 0:
                back.click()
        timer = QTimer(box)
        timer.timeout.connect(tick)
        timer.start(1000)
        tick()
        box.exec()
        return box.clickedButton() is keep

    def undo(self):
        if self.dirty() and QMessageBox.question(self, self.TITLE, "Undo the last save? Your unsaved changes will be lost too.") != QMessageBox.Yes:
            return
        try:
            core.undo()
        except (core.Invalid, OSError) as error:
            return self.problem("Nothing was undone", str(error))
        self.load(self.nav.currentRow())
        self.status.setText("The last save was undone")

    def preview(self):
        """Run Rofi on a temporary copy of its config."""
        try:
            text = core.rofi(self.data)
            alpha = core.env(self.data).strip().split("=")[1]
        except core.Invalid as error:
            return self.problem("The preview didn't start", str(error))
        folder = Path(tempfile.mkdtemp(prefix="desktop-studio-", dir=os.environ.get("XDG_RUNTIME_DIR")))
        shutil.copytree(core.CONF / "rofi", folder / "rofi")
        (folder / "rofi/studio.rasi").write_text(text, encoding="utf-8")
        colors = folder / "rofi/colors.rasi"
        colors.write_text(re.sub(r"(bg:\s+#[0-9a-fA-F]{6})[0-9a-fA-F]{2};", rf"\g<1>{alpha};", colors.read_text(encoding="utf-8")), encoding="utf-8")
        try:
            subprocess.Popen(["sh", "-c", 'rofi -show drun -config "$1/rofi/config.rasi" -theme "$1/rofi/launcher.rasi"; rm -rf -- "$1"', "sh", str(folder)],
                             start_new_session=True)
        except OSError as error:
            self.problem("The preview didn't start", str(error))

    def open_login(self):
        subprocess.Popen(["sddm-studio"], start_new_session=True)


def run():
    app = ui.application("Desktop Studio", "desktop-studio")
    window = Window()
    window.show()
    return app.exec()
