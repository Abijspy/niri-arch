import QtQuick
import QtQuick.Shapes

// Line icons on a 24x24 grid, drawn as vectors so the theme needs no icon font.
Item {
    id: root
    property string name
    property color color: "white"
    property real size: 20
    readonly property var paths: ({
        power: "M12 3 L12 12 M6.6 6.6 A8 8 0 1 0 17.4 6.6",
        restart: "M20 12 A8 8 0 1 1 17.4 6.1 M20 3 L20 8 L15 8",
        sleep: "M20 14 A8.5 8.5 0 1 1 10 4 A6.8 6.8 0 0 0 20 14",
        arrow: "M5 12 L19 12 M13 6 L19 12 L13 18",
        down: "M6 9 L12 15 L18 9",
        user: "M12 12 A4 4 0 1 0 12 4 A4 4 0 1 0 12 12 M4.5 20 A7.5 6 0 0 1 19.5 20",
        eye: "M2.5 12 Q12 1.5 21.5 12 Q12 22.5 2.5 12 M12 15 A3 3 0 1 0 12 9 A3 3 0 1 0 12 15",
        eyeOff: "M2.5 12 Q12 1.5 21.5 12 Q12 22.5 2.5 12 M4 20 L20 4",
        keyboard: "M3 6 L21 6 L21 18 L3 18 Z M7 10 L7.01 10 M12 10 L12.01 10 M17 10 L17.01 10 M8 14 L16 14",
        screen: "M3 5 L21 5 L21 16 L3 16 Z M8 20 L16 20 M12 16 L12 20"
    })
    width: size
    height: size

    Shape {
        width: 24
        height: 24
        scale: root.size / 24
        transformOrigin: Item.TopLeft
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeColor: root.color
            strokeWidth: 1.9
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg { path: root.paths[root.name] || "" }
        }
    }
}
