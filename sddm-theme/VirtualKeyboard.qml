import QtQuick
import QtQuick.VirtualKeyboard

// Loaded on demand, so the theme still works without qt6-virtualkeyboard.
InputPanel {
    property bool shown: false
    visible: shown
}
