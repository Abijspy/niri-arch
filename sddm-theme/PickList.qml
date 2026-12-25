import QtQuick
import QtQuick.Controls.Basic

// Popup list used for users, sessions and keyboard layouts.
Popup {
    id: root
    property var labels: []
    property int current: 0
    property real u: 1
    property color fill
    property color hoverFill
    property color ink
    property color accent
    property string family
    signal picked(int index)

    width: 260 * u
    padding: 8 * u
    focus: true
    onOpened: { list.currentIndex = current; list.forceActiveFocus() }
    enter: Transition { NumberAnimation { property: "opacity"; from: 0; to: 1; duration: 120 } }
    exit: Transition { NumberAnimation { property: "opacity"; from: 1; to: 0; duration: 90 } }
    background: Rectangle { color: root.fill; radius: 14 * root.u; border.color: root.hoverFill }

    contentItem: ListView {
        id: list
        implicitHeight: Math.min(contentHeight, 280 * root.u)
        clip: true
        model: root.labels
        spacing: 2 * root.u
        keyNavigationWraps: true
        function choose(i) { root.picked(i); root.close() }
        Keys.onReturnPressed: choose(currentIndex)
        Keys.onEnterPressed: choose(currentIndex)
        Keys.onSpacePressed: choose(currentIndex)
        delegate: Rectangle {
            required property int index
            required property string modelData
            width: ListView.view.width
            height: 40 * root.u
            radius: 9 * root.u
            color: ListView.isCurrentItem ? root.hoverFill : "transparent"
            Text {
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 12 * root.u }
                text: parent.modelData
                elide: Text.ElideRight
                color: parent.index === root.current ? root.accent : root.ink
                font.family: root.family
                font.pixelSize: 14 * root.u
                font.weight: parent.index === root.current ? Font.DemiBold : Font.Normal
            }
            MouseArea {
                anchors.fill: parent
                hoverEnabled: true
                onEntered: list.currentIndex = parent.index
                onClicked: list.choose(parent.index)
            }
        }
    }
}
