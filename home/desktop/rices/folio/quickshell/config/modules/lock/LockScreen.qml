import QtQuick
import Quickshell.Wayland
import qs.common
import qs.services
import qs.widgets

// Authentic Folio LockFace (exact seg6/dotfiles aesthetic + native PAM & fingerprint auth).
WlSessionLock {
    id: root

    locked: Lock.locked
    onSecureChanged: Lock.secure = secure

    WlSessionLockSurface {
        id: surface

        color: Theme.bg

        // Live dithered sky-time landscape at the bottom half (exact seg6 LockFace!).
        Picture {
            anchors.fill: parent
            now: Time.now
            live: root.locked
        }

        Rectangle {
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            height: Math.round(parent.height * 0.52)
            gradient: Gradient {
                GradientStop { position: 0.0; color: Theme.bg }
                GradientStop { position: 0.62; color: Theme.alpha(Theme.bg, 0.93) }
                GradientStop { position: 1.0; color: "transparent" }
            }
        }

        MouseArea {
            anchors.fill: parent
            hoverEnabled: true
            onPositionChanged: Lock.wake()
            onClicked: input.forceActiveFocus()
        }

        Row {
            anchors.top: parent.top
            anchors.right: parent.right
            anchors.topMargin: 20
            anchors.rightMargin: 28
            spacing: 16

            Small {
                visible: Niri.keyboardLayouts.length > 1
                lit: Niri.keyboardLayoutIdx !== 0
                color: Niri.keyboardLayoutIdx === 0 ? Theme.dim : Theme.signal
                text: Niri.keyboardLayout
            }

            Small {
                lit: false
                text: "LOCKED"
            }
        }

        Column {
            anchors.horizontalCenter: parent.horizontalCenter
            y: Math.max(50, Math.round((parent.height - height) * 0.33))
            width: Math.min(760, parent.width - 40)
            spacing: 12

            Small {
                anchors.horizontalCenter: parent.horizontalCenter
                text: Time.format("dddd, d MMMM")
                color: Theme.accent
            }

            StyledText {
                anchors.horizontalCenter: parent.horizontalCenter
                text: Time.format("HH:mm")
                font.family: Theme.fontSerif
                font.italic: true
                font.weight: Font.Normal
                font.pixelSize: Math.min(156, parent.width * 0.31, surface.height * 0.2)
            }

            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                height: 22
                spacing: 6

                transform: Translate { id: shift }

                SequentialAnimation {
                    id: shake
                    loops: 2
                    NumberAnimation { target: shift; property: "x"; to: -10; duration: 50 }
                    NumberAnimation { target: shift; property: "x"; to: 10; duration: 70 }
                    NumberAnimation { target: shift; property: "x"; to: 0; duration: 50 }
                }

                Connections {
                    target: Lock
                    function onRejected() { if (!Theme.reduceMotion) shake.restart(); }
                    function onPasswordChanged() {
                        if (input.text !== Lock.password)
                            input.text = Lock.password;
                    }
                }

                Repeater {
                    model: Math.min(input.text.length, 24)
                    Rectangle {
                        anchors.verticalCenter: parent.verticalCenter
                        width: 5
                        height: 5
                        radius: 2.5
                        color: Lock.checking ? Theme.dim : Theme.fg
                    }
                }

                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: 2
                    height: 16
                    color: Theme.accent
                    visible: !Lock.checking
                }
            }

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: Lock.checking ? "Checking."
                    : Lock.status !== "" ? Lock.status
                    : Lock.fingerprint === "waiting" ? "Touch the sensor, or type your password."
                    : Lock.fingerprint === "retry" ? "Not recognized, try again."
                    : "Type your password, then ↵."
                color: Lock.status !== "" || Lock.fingerprint === "retry" ? Theme.barAlert : Theme.dim
                font.family: Theme.fontSerif
                font.pixelSize: 19
                font.italic: true
                renderType: Text.NativeRendering
            }
        }

        TextInput {
            id: input
            width: 1
            height: 1
            opacity: 0
            focus: true
            echoMode: TextInput.NoEcho
            readOnly: Lock.checking

            Component.onCompleted: forceActiveFocus()
            onTextChanged: if (text !== Lock.password) {
                Lock.password = text;
                Lock.status = "";
            }

            Keys.onPressed: event => {
                Lock.wake();
                if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                    Lock.submit();
                    event.accepted = true;
                } else if (event.key === Qt.Key_Escape) {
                    Lock.password = "";
                    event.accepted = true;
                }
            }
        }
    }
}
