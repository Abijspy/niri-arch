import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Effects

Rectangle {
    id: root
    width: 1920
    height: 1080
    color: base

    // ---------- Settings (theme.conf, then theme.conf.user) ----------
    // SDDM hands every value over as text, so convert with a fallback.
    function str(key, fallback) { const v = config[key]; return v === undefined || v === null || v === "" ? fallback : String(v) }
    function num(key, fallback, low, high) {
        const v = parseFloat(str(key, fallback))
        return Math.max(low, Math.min(high, isNaN(v) ? fallback : v))
    }
    function flag(key, fallback) { return str(key, fallback ? "true" : "false").toLowerCase() === "true" }

    readonly property color base: str("baseColor", "#1e1e2e")
    readonly property color surface: str("surfaceColor", "#313244")
    readonly property color ink: str("textColor", "#cdd6f4")
    readonly property color dimInk: str("subtextColor", "#a6adc8")
    readonly property color accent: str("accentColor", "#cba6f7")
    readonly property color bad: str("errorColor", "#f38ba8")
    readonly property string family: str("fontFamily", "Inter")
    readonly property real u: Math.max(0.7, Math.min(width / 1920, height / 1080)) * num("uiScale", 100, 60, 200) / 100
    readonly property string side: str("panelPosition", "left")
    readonly property bool primary: typeof primaryScreen === "undefined" || primaryScreen
    readonly property bool clockFirst: flag("clockFirst", true)
    readonly property bool typeName: flag("askUserName", false) || userModel.count === 0

    // ---------- State ----------
    property bool open: !clockFirst
    property bool busy: false
    property int userIndex: Math.max(0, userModel.lastIndex)
    property int sessionIndex: Math.max(0, sessionModel.lastIndex)

    function roleList(model, role) {
        const out = []
        for (let i = 0; i < model.rowCount(); ++i)
            out.push(String(model.data(model.index(i, 0), Qt.UserRole + role) || ""))
        return out
    }
    readonly property var userNames: roleList(userModel, 1)
    readonly property var realNames: roleList(userModel, 2)
    readonly property var userIcons: roleList(userModel, 4)
    readonly property var sessionNames: roleList(sessionModel, 4)
    readonly property var userLabels: userNames.map((n, i) => realNames[i] || n)

    function reveal() {
        open = true
        if (typeName && nameField.text === "") nameField.forceActiveFocus()
        else password.forceActiveFocus()
    }
    function submit() {
        const name = typeName ? nameField.text : (userNames[userIndex] || "")
        if (busy || name === "") return
        busy = true
        message.text = ""
        unlockTimer.restart()
        sddm.login(name, password.text, sessionIndex)
    }

    // If the daemon never answers, let the person try again.
    Timer { id: unlockTimer; interval: 20000; onTriggered: root.busy = false }

    Connections {
        target: sddm
        function onLoginFailed() {
            root.busy = false
            password.text = ""
            message.text = qsTr("That password didn't work. Try again.")
            message.color = root.bad
            shake.restart()
            password.forceActiveFocus()
        }
        function onLoginSucceeded() { fadeOut.start() }
        function onInformationMessage(text) { message.text = text; message.color = root.dimInk }
    }

    // ---------- Background ----------
    Image {
        id: wall
        anchors.fill: parent
        source: root.str("background", "")
        fillMode: Image.PreserveAspectCrop
        asynchronous: false
        onStatusChanged: if (status === Image.Error && config.defaultBackground && source != Qt.resolvedUrl(config.defaultBackground)) source = config.defaultBackground
    }
    MultiEffect {
        anchors.fill: wall
        source: wall
        autoPaddingEnabled: false
        blurEnabled: true
        blurMax: 64
        blur: root.num("blurRadius", 40, 0, 64) / 64
        opacity: root.open ? 1 : 0
        visible: opacity > 0 && blur > 0
        Behavior on opacity { NumberAnimation { duration: 350; easing.type: Easing.OutCubic } }
    }
    Rectangle {
        anchors.fill: parent
        color: "black"
        opacity: root.num("dim", 25, 0, 100) / 100 * (root.open ? 1 : 0.6)
        Behavior on opacity { NumberAnimation { duration: 350 } }
    }
    MouseArea {
        anchors.fill: parent
        onClicked: if (!root.open) root.reveal(); else password.forceActiveFocus()
    }

    // ---------- Clock ----------
    Timer {
        interval: 1000; running: true; repeat: true; triggeredOnStart: true
        onTriggered: {
            const now = new Date()
            clock.text = Qt.formatTime(now, root.str("clockFormat", "HH:mm"))
            date.text = now.toLocaleDateString(Qt.locale(), root.str("dateFormat", "dddd, d MMMM"))
        }
    }
    Item {
        id: clockBox
        readonly property bool centered: !root.open || root.side === "center"
        readonly property bool compact: root.open && root.side === "center"
        // 0 left, 0.5 center, 1 right
        property real align: centered ? 0.5 : root.side === "right" ? 0 : 1
        width: Math.max(clock.width, date.width)
        x: centered ? (root.width - width) / 2
           : root.side === "right" ? 110 * root.u : root.width - width - 110 * root.u
        y: compact ? Math.max(24 * root.u, (panel.y - height) / 2)
           : root.open ? root.height - height - 110 * root.u : root.height * 0.24
        height: clock.height + date.height - 6 * root.u
        Behavior on x { NumberAnimation { duration: 420; easing.type: Easing.OutCubic } }
        Behavior on y { NumberAnimation { duration: 420; easing.type: Easing.OutCubic } }
        Text {
            id: clock
            x: (clockBox.width - width) * clockBox.align
            color: root.ink
            font { family: root.family; weight: Font.DemiBold; pixelSize: (clockBox.compact ? 84 : 148) * root.u; letterSpacing: -4 * root.u; features: { "tnum": 1 } }
            Behavior on font.pixelSize { NumberAnimation { duration: 420; easing.type: Easing.OutCubic } }
        }
        Text {
            id: date
            y: clock.height - 6 * root.u
            x: (clockBox.width - width) * clockBox.align
            color: root.ink
            opacity: 0.85
            font { family: root.family; pixelSize: (clockBox.compact ? 19 : 27) * root.u }
        }
    }
    Text {
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 64 * root.u }
        text: qsTr("Press any key to log in")
        color: root.ink
        opacity: root.open || !root.primary ? 0 : 0.75
        font { family: root.family; pixelSize: 17 * root.u }
        Behavior on opacity { NumberAnimation { duration: 200 } }
    }

    // Catches the first key press. A printable key also starts the password.
    Item {
        id: keyCatcher
        focus: !root.open
        Keys.onPressed: event => {
            if (root.open || !root.primary) return
            if ([Qt.Key_Shift, Qt.Key_Control, Qt.Key_Alt, Qt.Key_Meta, Qt.Key_CapsLock, Qt.Key_NumLock].includes(event.key)) return
            root.reveal()
            const typed = event.text
            if (!root.typeName && typed.length === 1 && typed.charCodeAt(0) > 32 && typed.charCodeAt(0) !== 127) password.text = typed
            event.accepted = true
        }
    }

    // ---------- Login panel ----------
    Rectangle {
        id: panel
        visible: root.primary && opacity > 0
        enabled: root.open
        opacity: root.open ? 1 : 0
        width: 430 * root.u
        height: form.implicitHeight + 80 * root.u
        x: (root.side === "center" ? (root.width - width) / 2
            : root.side === "right" ? root.width - width - 110 * root.u : 110 * root.u) + slide.x
        y: (root.height - height) / 2 + (root.side === "center" ? 50 * root.u : 0) - (keys.active && keys.item && keys.item.shown ? 150 * root.u : 0) + (root.open ? 0 : 26 * root.u)
        radius: root.num("cornerRadius", 22, 0, 60) * root.u
        color: Qt.rgba(root.base.r, root.base.g, root.base.b, root.num("panelOpacity", 78, 0, 100) / 100)
        border.color: Qt.rgba(root.ink.r, root.ink.g, root.ink.b, 0.10)
        Behavior on opacity { NumberAnimation { duration: 260 } }
        Behavior on y { NumberAnimation { duration: 350; easing.type: Easing.OutCubic } }

        QtObject { id: slide; property real x: 0 }
        SequentialAnimation {
            id: shake
            NumberAnimation { target: slide; property: "x"; to: -12 * root.u; duration: 50 }
            NumberAnimation { target: slide; property: "x"; to: 12 * root.u; duration: 80 }
            NumberAnimation { target: slide; property: "x"; to: -6 * root.u; duration: 70 }
            NumberAnimation { target: slide; property: "x"; to: 0; duration: 60 }
        }
        MouseArea { anchors.fill: parent }

        Column {
            id: form
            anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 40 * root.u }
            spacing: 14 * root.u

            Item {
                visible: root.flag("showAvatar", true)
                width: 104 * root.u
                height: width
                Rectangle {
                    anchors.fill: parent
                    radius: width / 2
                    color: root.surface
                    Icon { anchors.centerIn: parent; name: "user"; size: parent.width * 0.5; color: root.dimInk }
                }
                Image {
                    id: face
                    anchors.fill: parent
                    source: root.typeName ? "" : (root.userIcons[root.userIndex] || "")
                    sourceSize: Qt.size(256, 256)
                    fillMode: Image.PreserveAspectCrop
                    visible: false
                }
                Rectangle { id: faceMask; anchors.fill: parent; radius: width / 2; visible: false; layer.enabled: true }
                MultiEffect {
                    anchors.fill: parent
                    source: face
                    maskEnabled: true
                    maskSource: faceMask
                    maskThresholdMin: 0.5
                    maskSpreadAtMin: 1.0
                    visible: face.status === Image.Ready
                }
            }

            Column {
                width: parent.width
                spacing: 2 * root.u
                Text {
                    text: root.str("greeting", "")
                    visible: text !== ""
                    color: root.dimInk
                    font { family: root.family; pixelSize: 15 * root.u }
                }
                AbstractButton {
                    id: userButton
                    visible: !root.typeName
                    enabled: root.userNames.length > 1
                    width: Math.min(implicitWidth, parent.width)
                    focusPolicy: Qt.TabFocus
                    Accessible.name: qsTr("Choose user")
                    Keys.onReturnPressed: clicked()
                    onClicked: userList.open()
                    contentItem: Row {
                        spacing: 8 * root.u
                        Text {
                            text: root.userLabels[root.userIndex] || ""
                            width: Math.min(implicitWidth, 300 * root.u)
                            elide: Text.ElideRight
                            color: root.ink
                            font { family: root.family; weight: Font.DemiBold; pixelSize: 29 * root.u; underline: userButton.visualFocus }
                        }
                        Icon { visible: userButton.enabled; name: "down"; size: 20 * root.u; color: root.dimInk; anchors.verticalCenter: parent.verticalCenter }
                    }
                    PickList {
                        id: userList
                        y: userButton.height + 6 * root.u
                        labels: root.userLabels; current: root.userIndex
                        u: root.u; fill: root.base; hoverFill: root.surface; ink: root.ink; accent: root.accent; family: root.family
                        onPicked: i => { root.userIndex = i; password.text = ""; message.text = "" }
                        onClosed: password.forceActiveFocus()
                    }
                }
            }

            component Field: TextField {
                id: field
                width: form.width
                height: 52 * root.u
                leftPadding: 18 * root.u
                color: root.ink
                placeholderTextColor: root.dimInk
                selectionColor: root.accent
                selectedTextColor: root.base
                enabled: !root.busy
                font { family: root.family; pixelSize: 16 * root.u }
                background: Rectangle {
                    radius: 14 * root.u
                    color: root.surface
                    border.width: 2
                    border.color: field.activeFocus ? root.accent : "transparent"
                    Behavior on border.color { ColorAnimation { duration: 120 } }
                }
            }
            Field {
                id: nameField
                visible: root.typeName
                text: root.typeName ? userModel.lastUser : ""
                placeholderText: qsTr("User name")
                inputMethodHints: Qt.ImhNoAutoUppercase | Qt.ImhNoPredictiveText
                onAccepted: password.forceActiveFocus()
            }
            Item {
                width: parent.width
                height: password.height
                Field {
                    id: password
                    rightPadding: 104 * root.u
                    placeholderText: qsTr("Password")
                    echoMode: peek.checked ? TextInput.Normal : TextInput.Password
                    passwordCharacter: "●"
                    inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoAutoUppercase | Qt.ImhNoPredictiveText
                    onAccepted: root.submit()
                    Keys.onEscapePressed: { text = ""; if (root.clockFirst) { root.open = false; keyCatcher.forceActiveFocus() } }
                }
                IconButton {
                    id: peek
                    anchors { right: go.left; verticalCenter: parent.verticalCenter }
                    checkable: true
                    visible: password.text !== ""
                    u: root.u * 0.9; ink: root.dimInk; hoverFill: root.base
                    icon2: checked ? "eyeOff" : "eye"
                    Accessible.name: checked ? qsTr("Hide password") : qsTr("Show password")
                }
                AbstractButton {
                    id: go
                    anchors { right: parent.right; rightMargin: 6 * root.u; verticalCenter: parent.verticalCenter }
                    width: 46 * root.u
                    height: 40 * root.u
                    enabled: !root.busy
                    hoverEnabled: true
                    focusPolicy: Qt.TabFocus
                    Accessible.name: qsTr("Log in")
                    Keys.onReturnPressed: clicked()
                    onClicked: root.submit()
                    background: Rectangle {
                        radius: 10 * root.u
                        color: go.hovered ? Qt.lighter(root.accent, 1.08) : root.accent
                        opacity: root.busy ? 0.5 : 1
                        border.width: go.visualFocus ? 2 : 0
                        border.color: root.ink
                    }
                    contentItem: Item { Icon { anchors.centerIn: parent; name: "arrow"; size: 20 * root.u; color: root.base } }
                }
            }
            Text {
                id: message
                width: parent.width
                height: Math.max(implicitHeight, 20 * root.u)
                wrapMode: Text.WordWrap
                color: root.bad
                font { family: root.family; pixelSize: 14 * root.u }
                Text {
                    visible: keyboard.capsLock && message.text === ""
                    text: qsTr("Caps Lock is on")
                    color: root.dimInk
                    font: message.font
                }
            }
        }
    }

    // ---------- Corner controls ----------
    Rectangle {
        id: bar
        visible: root.primary && opacity > 0 && controls.implicitWidth > 0
        opacity: root.open ? 1 : 0
        anchors { top: parent.top; right: parent.right; margins: 32 * root.u }
        width: controls.implicitWidth + 12 * root.u
        height: controls.implicitHeight + 8 * root.u
        radius: height / 2
        color: panel.color
        Behavior on opacity { NumberAnimation { duration: 260 } }
        Row {
            id: controls
            anchors.centerIn: parent
            spacing: 2 * root.u
            component Ctl: IconButton { u: root.u; ink: root.ink; hoverFill: root.surface; font.family: root.family }
            Ctl {
                id: sessionButton
                visible: root.flag("showSessionButton", true) && root.sessionNames.length > 0
                icon2: "screen"
                text: root.sessionNames[root.sessionIndex] || ""
                tip: qsTr("Desktop session")
                hideTip: sessionList.visible
                onClicked: sessionList.open()
                PickList {
                    id: sessionList
                    y: sessionButton.height + 12 * root.u
                    labels: root.sessionNames; current: root.sessionIndex
                    u: root.u; fill: root.base; hoverFill: root.surface; ink: root.ink; accent: root.accent; family: root.family
                    onPicked: i => root.sessionIndex = i
                    onClosed: password.forceActiveFocus()
                }
            }
            Ctl {
                id: layoutButton
                visible: root.flag("showKeyboardLayout", true) && keyboard.enabled && keyboard.layouts.length > 1
                icon2: "keyboard"
                text: visible ? String(keyboard.layouts[keyboard.currentLayout].shortName).toUpperCase() : ""
                tip: qsTr("Keyboard layout")
                onClicked: { keyboard.currentLayout = (keyboard.currentLayout + 1) % keyboard.layouts.length; password.forceActiveFocus() }
            }
            Ctl {
                visible: root.flag("showVirtualKeyboard", true) && keys.status === Loader.Ready
                icon2: "keyboard"
                tip: qsTr("On-screen keyboard")
                onClicked: { keys.item.shown = !keys.item.shown; password.forceActiveFocus() }
            }
            Ctl { visible: root.flag("showPowerButtons", true) && sddm.canSuspend; icon2: "sleep"; tip: qsTr("Sleep"); onClicked: sddm.suspend() }
            Ctl { visible: root.flag("showPowerButtons", true) && sddm.canReboot; icon2: "restart"; tip: qsTr("Restart"); onClicked: sddm.reboot() }
            Ctl { visible: root.flag("showPowerButtons", true) && sddm.canPowerOff; icon2: "power"; tip: qsTr("Shut down"); onClicked: sddm.powerOff() }
        }
    }

    Loader {
        id: keys
        active: root.primary && root.flag("showVirtualKeyboard", true)
        source: "VirtualKeyboard.qml"
        width: Math.min(root.width, 1200 * root.u)
        anchors { bottom: parent.bottom; horizontalCenter: parent.horizontalCenter }
    }

    Rectangle {
        id: curtain
        anchors.fill: parent
        color: root.base
        opacity: 0
        NumberAnimation on opacity { id: fadeOut; running: false; to: 1; duration: 300 }
    }

    Component.onCompleted: { if (open) reveal(); else keyCatcher.forceActiveFocus() }
}
