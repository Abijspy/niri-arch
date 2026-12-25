"""Look and shared widgets of SDDM Studio and Desktop Studio."""
import os
import re
import sys
from pathlib import Path

from PySide6.QtCore import QEvent, QObject, Qt, Signal
from PySide6.QtGui import QColor, QFont, QFontDatabase, QIcon, QImageReader, QKeySequence, QPainter, QPainterPath, QPixmap, QShortcut
from PySide6.QtWidgets import (
    QApplication, QCheckBox, QColorDialog, QComboBox, QFontComboBox, QFrame, QHBoxLayout, QLabel, QLineEdit, QListWidget, QMainWindow,
    QMessageBox, QPushButton, QScrollArea, QSizePolicy, QSpinBox, QStackedWidget, QVBoxLayout, QWidget)

COLORS = {"base": "#1e1e2e", "mantle": "#181825", "surface": "#313244", "overlay": "#6c7086", "text": "#cdd6f4",
          "subtext": "#a6adc8", "accent": "#cba6f7", "red": "#f38ba8", "yellow": "#f9e2af"}  # until load_colors() finds the desktop palette


def load_colors():
    """Follow the desktop palette chosen with nr-theme, if there is one."""
    config = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config"))
    state = Path(os.environ.get("XDG_STATE_HOME", Path.home() / ".local/state"))
    try:
        name = (state / "niri-arch/theme").read_text().strip()
        rows = (config / f"niri-arch/palettes/{name}.conf").read_text().splitlines()
    except OSError:
        return
    for row in rows:
        key, _, value = row.partition("=")
        if key in COLORS and re.fullmatch(r"#[0-9a-fA-F]{6}", value):
            COLORS[key] = value


def style_sheet():
    text = """
    QWidget { background: @base; color: @text; font-size: 14px; }
    QToolTip { background: @surface; color: @text; border: none; padding: 6px; }
    QLabel, QCheckBox { background: transparent; }
    #side { background: @mantle; }
    #title { font-size: 24px; font-weight: 600; }
    #brand { font-size: 16px; font-weight: 600; padding: 6px 12px 14px 12px; }
    #hint, #origin { color: @subtext; font-size: 12px; }
    #danger { color: @yellow; font-size: 12px; }
    #heading { font-size: 15px; font-weight: 600; padding-top: 14px; }
    #row { background: @mantle; border-radius: 12px; }
    #plain { background: transparent; }
    #warn { background: @mantle; border: 1px solid @yellow; border-radius: 12px; }
    #foot { background: @mantle; }
    QListWidget { border: none; outline: none; background: transparent; }
    #modules, #plainlist { background: @base; border-radius: 9px; padding: 4px; }
    #plainlist { background: @mantle; }
    #modules::item { background: @surface; border-radius: 8px; padding: 7px 10px; margin: 2px; }
    #modules::item:selected { background: @accent; color: @base; }
    #plainlist::item { padding: 5px 8px; }
    QMenu { background: @surface; padding: 6px; border-radius: 9px; }
    QMenu::item { background: transparent; padding: 6px 16px; border-radius: 6px; }
    QMenu::item:selected { background: @accent; color: @base; }
    #nav::item { padding: 10px 12px; border-radius: 9px; margin: 1px 0; color: @subtext; }
    #nav::item:hover { background: @base; }
    #nav::item:selected { background: @surface; color: @text; }
    #cards::item { border-radius: 14px; padding: 10px; border: 2px solid transparent; }
    #cards::item:hover { background: @mantle; }
    #cards::item:selected { background: @mantle; border-color: @accent; color: @text; }
    QLineEdit, QSpinBox, QComboBox { background: @surface; border: 2px solid @surface; border-radius: 9px; padding: 6px 10px; min-height: 20px; selection-background-color: @accent; selection-color: @base; }
    QLineEdit:focus, QSpinBox:focus, QComboBox:focus { border-color: @accent; }
    QComboBox::drop-down { border: none; width: 26px; }
    QComboBox::down-arrow { image: url(@down); width: 14px; height: 14px; }
    QComboBox QAbstractItemView { background: @surface; border: none; padding: 4px; selection-background-color: @accent; selection-color: @base; }
    QPushButton { background: @surface; border: 2px solid @surface; border-radius: 9px; padding: 7px 16px; }
    QPushButton:hover { border-color: @overlay; }
    QPushButton:focus { border-color: @accent; }
    QPushButton:disabled { color: @overlay; }
    QPushButton#primary { background: @accent; border-color: @accent; color: @base; font-weight: 600; }
    QPushButton#primary:hover { border-color: @text; }
    QPushButton#primary:disabled { background: @surface; border-color: @surface; color: @overlay; }
    QPushButton#flat { background: transparent; border-color: transparent; color: @subtext; padding: 4px 8px; }
    QPushButton#flat:hover { color: @text; }
    QPushButton#flat:focus { border-color: @accent; }
    QCheckBox::indicator { width: 20px; height: 20px; border-radius: 6px; background: @surface; border: 2px solid @overlay; }
    QCheckBox::indicator:checked { background: @accent; border-color: @accent; image: url(@check); }
    QCheckBox::indicator:focus { border-color: @text; }
    QScrollArea { border: none; }
    QScrollBar:vertical { background: transparent; width: 10px; }
    QScrollBar::handle:vertical { background: @surface; border-radius: 5px; min-height: 40px; }
    QScrollBar::add-line, QScrollBar::sub-line, QScrollBar::add-page, QScrollBar::sub-page { height: 0; background: transparent; }
    """
    here = Path(__file__).resolve().parent
    colors = dict(COLORS, check=str(here / "check.svg"), down=str(here / "down.svg"))
    return re.sub(r"@(\w+)", lambda m: colors.get(m.group(1), m.group(0)), text)


def rounded(path, size, colors=None):
    """A cropped, rounded thumbnail, with an optional strip of color dots."""
    out = QPixmap(size)
    out.fill(Qt.transparent)
    painter = QPainter(out)
    painter.setRenderHint(QPainter.Antialiasing)
    clip = QPainterPath()
    clip.addRoundedRect(out.rect(), 10, 10)
    painter.setClipPath(clip)
    painter.fillRect(out.rect(), QColor(COLORS["surface"]))
    reader = QImageReader(str(path)) if path else QImageReader()
    if path and reader.canRead():
        full = reader.size()
        if full.isValid():
            reader.setScaledSize(full.scaled(size, Qt.KeepAspectRatioByExpanding))
        image = reader.read()
        painter.drawImage((size.width() - image.width()) // 2, (size.height() - image.height()) // 2, image)
    else:
        painter.setPen(QColor(COLORS["subtext"]))
        painter.drawText(out.rect(), Qt.AlignCenter, "" if colors else "No picture")
    for number, color in enumerate(colors or []):
        painter.setPen(Qt.NoPen)
        painter.setBrush(QColor(color))
        painter.drawEllipse(10 + number * 18, size.height() - 22, 14, 14)
    painter.end()
    return out


def icon(pixmap):
    """An icon that Qt does not tint when its item is selected."""
    out = QIcon(pixmap)
    out.addPixmap(pixmap, QIcon.Selected)
    return out


class NoWheel(QObject):
    """Scrolling the page must not change values under the pointer."""
    def eventFilter(self, widget, event):
        if event.type() == QEvent.Wheel and not widget.hasFocus():
            event.ignore()
            return True
        return False


class ColorField(QWidget):
    changed = Signal(str)

    def __init__(self, value):
        super().__init__(objectName="plain")
        self.edit = QLineEdit(value)
        self.edit.setMaximumWidth(110)
        self.swatch = QPushButton()
        self.swatch.setFixedSize(38, 34)
        self.swatch.setAccessibleName("Choose color")
        box = QHBoxLayout(self)
        box.setContentsMargins(0, 0, 0, 0)
        box.addWidget(self.swatch)
        box.addWidget(self.edit)
        self.edit.textChanged.connect(self.typed)
        self.swatch.clicked.connect(self.choose)
        self.paint(value)

    def paint(self, value):
        self.swatch.setStyleSheet(f"background: {value}; border: 2px solid {COLORS['overlay']}; padding: 0;")

    def typed(self, value):
        if re.fullmatch(r"#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})", value):
            self.paint(value)
            self.changed.emit(value)

    def choose(self):
        color = QColorDialog.getColor(QColor(self.edit.text()), self.window(), "Choose color")
        if color.isValid():
            self.edit.setText(color.name())


class StudioWindow(QMainWindow):
    """Sidebar, pages of rows, and a bar with Undo, Preview and Save.

    Subclasses set TITLE and PAGES and provide save(), undo(), preview() and dirty().
    """
    TITLE = ""
    PAGES = []

    def __init__(self):
        super().__init__()
        self.setWindowTitle(self.TITLE)
        self.resize(1060, 740)
        self.no_wheel = NoWheel(self)
        self.build()

    def choices(self, kind):
        return None

    # ---------- frame ----------
    def build(self):
        side = QWidget(objectName="side")
        side.setFixedWidth(200)
        column = QVBoxLayout(side)
        column.setContentsMargins(12, 18, 12, 12)
        column.addWidget(QLabel(self.TITLE, objectName="brand"))
        self.nav = QListWidget(objectName="nav")
        self.nav.addItems(self.PAGES)
        self.nav.currentRowChanged.connect(lambda i: self.stack.setCurrentIndex(i))
        column.addWidget(self.nav, 1)
        self.side_column = column

        self.stack = QStackedWidget()
        self.status = QLabel("", objectName="hint")
        self.undo_button = QPushButton("Undo last save", clicked=self.undo)
        self.preview_button = QPushButton("Preview", clicked=self.preview)
        self.save_button = QPushButton("Save", objectName="primary", clicked=self.save)
        foot = QWidget(objectName="foot")
        bar = QHBoxLayout(foot)
        bar.setContentsMargins(20, 12, 20, 12)
        bar.addWidget(self.status, 1)
        for button in (self.undo_button, self.preview_button, self.save_button):
            bar.addWidget(button)

        right = QWidget()
        rows = QVBoxLayout(right)
        rows.setContentsMargins(0, 0, 0, 0)
        rows.setSpacing(0)
        rows.addWidget(self.stack, 1)
        rows.addWidget(foot)
        center = QWidget()
        both = QHBoxLayout(center)
        both.setContentsMargins(0, 0, 0, 0)
        both.setSpacing(0)
        both.addWidget(side)
        both.addWidget(right, 1)
        self.setCentralWidget(center)
        QShortcut(QKeySequence.Save, self, self.save)

    def page(self, title, hint=""):
        area = QScrollArea()
        area.setWidgetResizable(True)
        body = QWidget()
        column = QVBoxLayout(body)
        column.setContentsMargins(28, 24, 28, 24)
        column.setSpacing(8)
        column.addWidget(QLabel(title, objectName="title"))
        if hint:
            label = QLabel(hint, objectName="hint")
            label.setWordWrap(True)
            column.addWidget(label)
        column.addSpacing(6)
        area.setWidget(body)
        return area, column

    def row(self, label, control, hint="", origin="", danger=False, reset=None, reset_text="Reset"):
        frame = QFrame(objectName="row")
        line = QHBoxLayout(frame)
        line.setContentsMargins(16, 11, 12, 11)
        words = QVBoxLayout()
        words.setSpacing(2)
        name = QLabel(label)
        name.setBuddy(control)
        words.addWidget(name)
        control.setAccessibleName(label)
        for text, kind in ((hint, "danger" if danger else "hint"), (origin, "origin")):
            if text:
                small = QLabel(text, objectName=kind)
                small.setWordWrap(True)
                words.addWidget(small)
        line.addLayout(words, 1)
        line.addWidget(control)
        if reset:
            button = QPushButton(reset_text, objectName="flat", clicked=reset)
            button.setAccessibleName(f"{reset_text} {label}")
            line.addWidget(button)
        return frame

    def combo(self, options, current, editable=False):
        box = QComboBox()
        box.setEditable(editable)
        box.addItems(options)
        if current not in options:
            box.insertItem(0, current)
        box.setCurrentText(current)
        box.installEventFilter(self.no_wheel)
        return box

    def control(self, kind, value, write, low=0, high=2_000_000):
        if kind == "bool":
            box = QCheckBox()
            box.setChecked(value.lower() == "true")
            box.toggled.connect(lambda on: write("true" if on else "false"))
            return box
        if kind == "color":
            field = ColorField(value)
            field.changed.connect(write)
            return field
        if kind == "int" and re.fullmatch(r"-?\d+", value):
            spin = QSpinBox()
            spin.setRange(low, high)
            spin.setValue(int(value))
            spin.setButtonSymbols(QSpinBox.NoButtons)  # type, or use the arrow keys
            spin.setFixedWidth(110)
            spin.valueChanged.connect(lambda n: write(str(n)))
            spin.installEventFilter(self.no_wheel)
            return spin
        if kind == "font":
            fonts = QFontComboBox()
            fonts.setCurrentFont(QFont(value.split(",")[0]))
            fonts.setEditText(value.split(",")[0])
            fonts.setMaximumWidth(280)
            fonts.currentTextChanged.connect(write)
            fonts.installEventFilter(self.no_wheel)
            return fonts
        blank, options = self.choices(kind) or (None, None)
        if options or kind.startswith("choice:"):
            names = ([blank] if blank else []) + (options() if options else kind[7:].split("|"))
            box = self.combo(names, value or blank or names[0])
            box.setMinimumWidth(190)
            box.currentTextChanged.connect(lambda text: write("" if text == blank else text))
            return box
        edit = QLineEdit(value)
        edit.setMinimumWidth(300)
        edit.setSizePolicy(QSizePolicy.Preferred, QSizePolicy.Fixed)
        edit.textChanged.connect(write)
        return edit

    def problem(self, title, text):
        box = QMessageBox(QMessageBox.Warning, self.TITLE, title, QMessageBox.Ok, self)
        box.setInformativeText(text)
        box.exec()

    def closeEvent(self, event):
        if self.dirty() and QMessageBox.question(self, self.TITLE, "Close without saving your changes?",
                                                 QMessageBox.Discard | QMessageBox.Cancel, QMessageBox.Cancel) != QMessageBox.Discard:
            event.ignore()


def application(title, app_id):
    load_colors()
    app = QApplication.instance() or QApplication(sys.argv[:1])
    app.setApplicationName(title)
    app.setDesktopFileName(app_id)
    app.setStyle("Fusion")
    app.setStyleSheet(style_sheet())
    if "Inter" in QFontDatabase.families():
        app.setFont(QFont("Inter"))
    return app
