import QtQuick
import QtQuick.Controls.Basic

AbstractButton {
    id: root
    property string icon2
    property string tip
    property real u: 1
    property color ink: "white"
    property bool hideTip: false
    property color hoverFill: "#30ffffff"

    implicitHeight: 42 * u
    implicitWidth: text ? row.implicitWidth + 28 * u : implicitHeight
    hoverEnabled: true
    focusPolicy: Qt.TabFocus
    Accessible.name: tip || text
    Keys.onReturnPressed: clicked()
    Keys.onEnterPressed: clicked()

    background: Rectangle {
        radius: height / 2
        color: root.hovered || root.down ? root.hoverFill : "transparent"
        border.width: root.visualFocus ? 2 : 0
        border.color: root.ink
        Behavior on color { ColorAnimation { duration: 120 } }
    }
    contentItem: Item {
        Row {
            id: row
            anchors.centerIn: parent
            spacing: 9 * root.u
            Icon {
                name: root.icon2
                size: 19 * root.u
                color: root.ink
                anchors.verticalCenter: parent.verticalCenter
            }
            Text {
                visible: root.text !== ""
                text: root.text
                color: root.ink
                font.family: root.font.family
                font.pixelSize: 14 * root.u
                anchors.verticalCenter: parent.verticalCenter
            }
        }
    }
    ToolTip {
        id: hint
        visible: root.hovered && !root.hideTip && root.tip !== ""
        delay: 500
        text: root.tip
        y: root.height + 10 * root.u
        background: Rectangle { color: root.hoverFill; radius: 8 * root.u }
        contentItem: Text { text: hint.text; color: root.ink; font: hint.font }
        font.family: root.font.family
        font.pixelSize: 13 * root.u
    }
}
