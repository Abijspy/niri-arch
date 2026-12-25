"""The SDDM Studio window."""
import json
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

from PySide6.QtCore import QSize, Qt, QThread, Signal
from PySide6.QtGui import QColor, QIcon, QPainter, QPixmap
from PySide6.QtWidgets import (
    QApplication, QFileDialog, QFrame, QGridLayout, QHBoxLayout, QLabel, QListWidget, QListWidgetItem, QMessageBox, QPushButton, QWidget)

import core
import ui
from ui import COLORS, rounded


def preview(theme, values, images=None, variant=None):
    """Open SDDM's own greeter in test mode on a temporary copy with unsaved changes."""
    names = ["sddm-greeter-qt6"] if theme.qt6 else ["sddm-greeter"]
    greeter = next((shutil.which(n) for n in names if shutil.which(n)), None)
    if not greeter:
        raise RuntimeError(f"{names[0]} is not installed, so this theme can't be previewed.")
    folder = Path(tempfile.mkdtemp(prefix="sddm-studio-", dir=os.environ.get("XDG_RUNTIME_DIR")))
    copy = folder / theme.id
    shutil.copytree(theme.folder, copy)
    if variant:
        meta = copy / "metadata.desktop"
        meta.write_text(re.sub(r"^ConfigFile=.*$", lambda _: f"ConfigFile={variant}", meta.read_text(), count=1, flags=re.M))
    sections = {}
    for full, value in values.items():
        section, _, key = full.rpartition("/")
        value = value.replace("\\", "\\\\").replace('"', '\\"')
        sections.setdefault(section or "General", []).append(f'{key}="{value}"')
    Path(f"{copy / (variant or theme.config_file)}.user").write_text(
        "\n".join(f"[{s}]\n" + "\n".join(rows) + "\n" for s, rows in sections.items()))
    for target, source in (images or {}).items():
        shutil.copyfile(source, copy / target)
    # The shell removes the copy when the preview window closes.
    return subprocess.Popen(["sh", "-c", '"$1" --test-mode --theme "$2"; rm -rf -- "$3"', "sh", greeter, str(copy), str(folder)],
                            start_new_session=True)


class Saver(QThread):
    result = Signal(bool, str)

    def __init__(self, requests):
        super().__init__()
        self.requests = requests

    def run(self):
        try:
            self.result.emit(True, core.call_helper(self.requests))
        except Exception as error:  # shown to the user
            self.result.emit(False, str(error))


class Window(ui.StudioWindow):
    TITLE = "SDDM Studio"
    PAGES = ["Theme", "Appearance", "Login", "Users", "Display", "Advanced"]

    def __init__(self):
        super().__init__()
        self.saver = None
        self.preview_button.setToolTip("Open the login screen in a window, with unsaved changes. Close the window to end it.")
        self.load()

    def choices(self, kind):
        """Menus that only SDDM has: (label of the empty choice, names)."""
        return {"user": ("Off", core.users), "session": ("Last used", core.sessions), "cursor": ("Default", core.cursor_themes)}.get(kind)

    def load(self, page=0):
        """Read everything from disk and forget unsaved changes."""
        self.themes = {t.id: t for t in core.themes()}
        self.now = core.effective()
        self.saved = core.parse_conf(core.OWN_CONF)
        self.conf = dict(self.saved)
        self.looks = {t.id: t.user() for t in self.themes.values()}
        self.saved_looks = {k: dict(v) for k, v in self.looks.items()}
        self.images = {}    # (theme, key) -> (source file, value)
        self.variants = {}  # theme -> config file
        self.rebuild(page)

    def rebuild(self, page=None, scroll=0):
        page = self.nav.currentRow() if page is None else page
        while self.stack.count():
            old = self.stack.widget(0)
            self.stack.removeWidget(old)
            old.deleteLater()
        for name in self.PAGES:
            make = {"Theme": self.theme_page, "Appearance": self.look_page}.get(name)
            self.stack.addWidget(make() if make else self.settings_page(name))
        self.nav.setCurrentRow(page)
        self.stack.setCurrentIndex(page)
        if scroll:
            area = self.stack.currentWidget()
            QApplication.processEvents()
            area.verticalScrollBar().setValue(scroll)
        self.refresh()

    # ---------- values ----------
    def value(self, item):
        """What a setting will be after saving."""
        if item in self.conf:
            return self.conf[item]
        value, origin = self.now.get(item, (core.KNOWN[item][1], None))
        return core.KNOWN[item][1] if origin == core.OWN_CONF else value

    def set_value(self, item, value):
        base = core.KNOWN[item][1]
        for path in core.conf_files():
            if path != core.OWN_CONF:
                base = core.parse_conf(path).get(item, base)
        if value == base:
            self.conf.pop(item, None)
        else:
            self.conf[item] = value
        self.refresh()

    def theme(self):
        return self.themes.get(self.value(("Theme", "Current")))

    def set_look(self, theme, key, value, default):
        if value == default:
            self.looks[theme.id].pop(key, None)
        else:
            self.looks[theme.id][key] = value
        self.refresh()

    def dirty(self):
        return (self.conf != self.saved) + sum(self.looks[t] != self.saved_looks[t] for t in self.looks) + len(self.variants)

    def refresh(self):
        dirty = bool(self.dirty())
        self.save_button.setEnabled(dirty and self.saver is None)
        self.preview_button.setEnabled(self.theme() is not None)
        self.undo_button.setEnabled(self.saver is None)
        self.status.setText("Unsaved changes" if dirty else "Changes show at the next login screen")

    # ---------- pages ----------
    def theme_page(self):
        area, column = self.page("Theme", f"Themes installed in {core.THEMES}")
        if not self.themes:
            column.addWidget(QLabel("No themes are installed there yet."))
        cards = QListWidget(objectName="cards")
        cards.setViewMode(QListWidget.IconMode)
        cards.setIconSize(QSize(224, 126))
        cards.setGridSize(QSize(262, 194))
        cards.setResizeMode(QListWidget.Adjust)
        cards.setMovement(QListWidget.Static)
        cards.setWordWrap(True)
        for theme in self.themes.values():
            look = theme.defaults() | self.looks[theme.id]
            picture = next((theme.resolve(v) for k, v in look.items() if core.field_kind(k, v) == "image" and theme.resolve(v)), None)
            shot = theme.screenshot if theme.screenshot and theme.screenshot.is_file() else picture
            item = QListWidgetItem(ui.icon(rounded(shot, QSize(224, 126))), theme.name)
            item.setData(Qt.UserRole, theme.id)
            item.setToolTip(theme.description)
            item.setTextAlignment(Qt.AlignHCenter)
            cards.addItem(item)
            if theme.id == self.value(("Theme", "Current")):
                cards.setCurrentItem(item)
        cards.currentItemChanged.connect(lambda item, _: item and self.pick_theme(item.data(Qt.UserRole)))
        cards.setMinimumHeight(420)
        column.addWidget(cards, 1)
        return area

    def pick_theme(self, name):
        self.set_value(("Theme", "Current"), name)
        old = self.stack.widget(1)
        self.stack.insertWidget(1, self.look_page())
        self.stack.removeWidget(old)
        old.deleteLater()

    def look_page(self):
        theme = self.theme()
        if not theme:
            area, column = self.page("Appearance", "Choose a theme first.")
            column.addStretch(1)
            return area
        area, column = self.page("Appearance", f"Settings of the theme “{theme.name}”. Its own files stay unchanged, so Reset always works.")
        variant = self.variants.get(theme.id)
        defaults = core.parse_theme_conf(theme.folder / variant) if variant else theme.defaults()
        look = self.looks[theme.id]

        presets = theme.presets()
        if presets:
            column.addWidget(QLabel("Color presets", objectName="heading"))
            grid = QGridLayout()
            grid.setSpacing(8)
            for number, (name, values) in enumerate(presets.items()):
                button = QPushButton(name.replace("-", " ").title())
                accent = next((v for k, v in values.items() if "accent" in k.lower() and re.fullmatch(r"#\w{6}", v)), COLORS["accent"])
                dot = QPixmap(14, 14)
                dot.fill(Qt.transparent)
                painter = QPainter(dot)
                painter.setRenderHint(QPainter.Antialiasing)
                painter.setBrush(QColor(accent))
                painter.setPen(Qt.NoPen)
                painter.drawEllipse(0, 0, 14, 14)
                painter.end()
                button.setIcon(QIcon(dot))
                button.clicked.connect(lambda _=False, v=values: self.apply_preset(theme, v, defaults))
                grid.addWidget(button, number // 3, number % 3)
            column.addLayout(grid)
        variants = theme.variants()
        if variants:
            combo = self.combo(variants, variant or theme.config_file)
            combo.currentTextChanged.connect(lambda text: self.pick_variant(theme, text))
            column.addWidget(self.row("Style", combo, "This theme ships several ready-made styles."))

        extra = {}
        try:
            extra = json.loads((theme.folder / "studio.json").read_text(encoding="utf-8"))
        except (OSError, ValueError):
            pass
        section = None
        if not defaults:
            column.addWidget(QLabel("This theme has no settings."))
        for key, default in defaults.items():
            group, _, short = key.rpartition("/")
            if group != section and (group or section is not None):
                column.addWidget(QLabel(group or "General", objectName="heading"))
            section = group
            info = extra.get(key, {})
            words = re.sub(r"(?<=[a-z0-9])(?=[A-Z])|[-_]+", " ", short).strip()
            label = info.get("label") or words[:1].upper() + words[1:].lower()
            kind = info.get("kind") or core.field_kind(key, default)
            write = lambda value, k=key, d=default: self.set_look(theme, k, value, d)
            if kind == "image":
                control = self.image_field(theme, key, default)
            else:
                control = self.control(kind, look.get(key, default), write, info.get("min", -99999), info.get("max", 99999))
            reset = (lambda _=False, k=key: self.reset_look(theme, k)) if key in look else None
            column.addWidget(self.row(label, control, info.get("help", ""), reset=reset))
        column.addStretch(1)
        return area

    def rebuild_here(self):
        self.rebuild(scroll=self.stack.currentWidget().verticalScrollBar().value())

    def reset_look(self, theme, key):
        self.looks[theme.id].pop(key, None)
        self.images.pop((theme.id, key), None)
        self.rebuild_here()

    def apply_preset(self, theme, values, defaults):
        for key, value in values.items():
            self.images.pop((theme.id, key), None)
            self.set_look(theme, key, value, defaults.get(key))
        self.rebuild_here()

    def pick_variant(self, theme, name):
        if name == theme.config_file:
            self.variants.pop(theme.id, None)
            self.looks[theme.id] = dict(self.saved_looks[theme.id])
        else:
            self.variants[theme.id] = name
            self.looks[theme.id] = core.parse_theme_conf(f"{theme.folder / name}.user")
        self.rebuild_here()

    def image_field(self, theme, key, default):
        value = self.looks[theme.id].get(key, default)
        pending = self.images.get((theme.id, key))
        box = QWidget(objectName="plain")
        line = QHBoxLayout(box)
        line.setContentsMargins(0, 0, 0, 0)
        thumb = QLabel()
        thumb.setPixmap(rounded(pending[0] if pending else theme.resolve(value), QSize(128, 72)))
        button = QPushButton("Choose…", clicked=lambda: self.choose_image(theme, key, default))
        button.setAccessibleName("Choose picture")
        line.addWidget(thumb)
        line.addWidget(button)
        return box

    def choose_image(self, theme, key, default):
        start = next((p for p in (Path.home() / "Pictures/Wallpapers", Path.home() / "Pictures") if p.is_dir()), Path.home())
        name, _ = QFileDialog.getOpenFileName(self, "Choose a picture", str(start), "Pictures (*.png *.jpg *.jpeg *.webp)")
        if name:
            self.use_image(theme, key, default, name)

    def use_image(self, theme, key, default, name):
        try:
            _, value = core.image_request(theme, default, name)
        except (OSError, ValueError) as error:
            return self.problem("That picture can't be used", str(error))
        self.images[(theme.id, key)] = (name, value)
        self.set_look(theme, key, value, default)
        self.rebuild_here()

    def settings_page(self, name):
        hints = {"Advanced": "Wrong values here can keep the login screen from starting. If that happens, press Ctrl+Alt+F3, log in, and run: "
                             "sudo rm /etc/sddm.conf.d/zz-sddm-studio.conf"}
        area, column = self.page(name, hints.get(name, ""))
        mine = [(s, k) for page, s, k, *_ in core.SCHEMA if page == name]
        blocked = [b for b in core.overriders(set(mine) | ({("Theme", "Current")} if name == "Login" else set()))]
        if blocked:
            column.addWidget(self.warning(blocked))
        for page, section, key, kind, _, label, hint in core.SCHEMA:
            if page != name:
                continue
            item = (section, key)
            origin = self.now.get(item, (None, None))[1]
            note = f"Currently set in {origin}" if origin and origin != core.OWN_CONF else ""
            control = self.control(kind, self.value(item), lambda value, i=item: self.set_value(i, value))
            reset = (lambda _=False, i=item: (self.conf.pop(i, None), self.rebuild_here())) if item in self.conf else None
            column.addWidget(self.row(label, control, hint, note, danger=item == ("Autologin", "User"), reset=reset))
        if name == "Users":
            column.addWidget(QLabel("Pictures", objectName="heading"))
            for user in core.users():
                button = QPushButton("Choose…", clicked=lambda _=False, u=user: self.choose_face(u))
                column.addWidget(self.row(user, button, "Saved right away"))
        column.addStretch(1)
        return area

    def warning(self, blocked):
        frame = QFrame(objectName="warn")
        line = QHBoxLayout(frame)
        line.setContentsMargins(16, 12, 12, 12)
        names = ", ".join(f"{k} in {p}" for p, _, k in blocked)
        text = QLabel(f"These settings are also set in files that SDDM reads later, so those win over what you choose here: {names}.")
        text.setWordWrap(True)
        line.addWidget(text, 1)
        line.addWidget(QPushButton("Manage them here", clicked=lambda: self.take_over(blocked)))
        return frame

    def take_over(self, blocked):
        """Comment the lines out elsewhere and keep their values in our file."""
        values, files = dict(self.saved), {}
        for path, section, key in blocked:
            values[(section, key)] = core.parse_conf(path)[(section, key)]
            files.setdefault(str(path), []).append([section, key])
        self.run([{"op": "release", "file": f, "items": i} for f, i in files.items()] + [self.config_request(values)])

    # ---------- actions ----------
    def config_request(self, values):
        return {"op": "config", "values": [[s, k, v] for (s, k), v in values.items()]}

    def requests(self):
        out = []
        for value in self.conf.values():
            core.check_value(value)
        if self.conf != self.saved:
            out.append(self.config_request(self.conf))
        for name, look in self.looks.items():
            theme = self.themes[name]
            for (owner, key), (source, value) in self.images.items():
                if owner == name and look.get(key) == value:
                    out.append(core.image_request(theme, self.default_of(theme, key), source)[0])
            if name in self.variants:
                # Two saves would be needed to write both, so the variant goes first and alone.
                out.append({"op": "theme_variant", "theme": name, "file": self.variants[name]})
            elif look != self.saved_looks[name]:
                out.append({"op": "theme_config", "theme": name, "values": look})
        return out

    def default_of(self, theme, key):
        variant = self.variants.get(theme.id)
        return (core.parse_theme_conf(theme.folder / variant) if variant else theme.defaults()).get(key, "")

    def save(self):
        if self.saver or not self.dirty():
            return
        user = self.conf.get(("Autologin", "User"))
        if user and user != self.saved.get(("Autologin", "User")):
            answer = QMessageBox.question(self, "SDDM Studio", f"Turn on automatic login for {user}?\n\nAnyone who starts this computer will get "
                                          "into this account without a password.", QMessageBox.Yes | QMessageBox.Cancel, QMessageBox.Cancel)
            if answer != QMessageBox.Yes:
                return
        try:
            requests = self.requests()
        except (OSError, ValueError) as error:
            return self.problem("Not saved", str(error))
        # A new variant has its own settings file, so its settings need a second pass.
        later = [{"op": "theme_config", "theme": t, "values": self.looks[t]} for t, v in self.variants.items()
                 if self.looks[t] != core.parse_theme_conf(f"{self.themes[t].folder / v}.user")]
        self.run(requests, later)

    def run(self, requests, later=None):
        if self.saver:
            return
        self.saver = Saver(requests)
        self.later = later
        self.saver.result.connect(self.finished)  # a bound method, so it runs in the window's thread
        self.refresh()
        self.status.setText("Saving…")
        self.saver.start()

    def finished(self, ok, text):
        self.saver.wait()
        self.saver = None
        if not ok:
            self.refresh()
            return self.problem("Not saved", text)
        if self.later:
            return self.run(self.later)
        self.load(self.nav.currentRow())
        self.status.setText(text)

    def undo(self):
        if self.dirty() and QMessageBox.question(self, "SDDM Studio", "Undo the last save? Your unsaved changes will be lost too.") != QMessageBox.Yes:
            return
        self.run([{"op": "undo"}])

    def choose_face(self, user):
        name, _ = QFileDialog.getOpenFileName(self, f"Choose a picture for {user}", str(Path.home()), "Pictures (*.png *.jpg *.jpeg *.webp)")
        if not name:
            return
        if self.dirty():
            return self.problem("Save your changes first", "Pictures are saved right away, which would drop your other unsaved changes.")
        import base64
        self.run([{"op": "face", "user": user, "name": Path(name).name, "data": base64.b64encode(Path(name).read_bytes()).decode()}])

    def preview(self):
        theme = self.theme()
        folder = {k: core.image_request(theme, self.default_of(theme, k), s)[0] for (t, k), (s, _) in self.images.items() if t == theme.id}
        images = {f"{r['folder']}/{r['name']}": self.images[(theme.id, k)][0] for k, r in folder.items()}
        try:
            preview(theme, self.looks[theme.id], images, self.variants.get(theme.id))
        except (OSError, RuntimeError) as error:
            self.problem("The preview didn't start", str(error))

def run():
    app = ui.application("SDDM Studio", "sddm-studio")
    window = Window()
    window.show()
    return app.exec()
