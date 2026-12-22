import QtQuick
import Quickshell.Wayland
import qs.common
import qs.services
import qs.widgets

WlSessionLock {
    id: root

    locked: Lock.locked
    onSecureChanged: Lock.secure = secure

    WlSessionLockSurface {
        id: surface

        color: Theme.bg

        Loader {
            active: Theme.mono
            anchors.fill: parent
            sourceComponent: Picture {
                live: false
                gale: 0
                opacity: 0.73
            }
        }

        // Keep the clock and authentication feedback on an unbroken ink surface.
        Rectangle {
            visible: Theme.mono
            width: parent.width
            height: Math.max(parent.height * 0.49, 300)
            gradient: Gradient {
                GradientStop { position: 0.65; color: Theme.bg }
                GradientStop { position: 1; color: Theme.alpha(Theme.bg, 0) }
            }
        }

        Contours {
            visible: !Theme.mono
            anchors.fill: parent
            live: false
            opacity: 0.7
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
            id: clock
            readonly property bool centered: Theme.mono
            readonly property int inset: Math.round(Math.min(surface.width, surface.height) * 0.08)
            x: centered ? Math.round((surface.width - width) / 2) : inset
            y: Theme.mono ? Math.round(surface.height * 0.09) : surface.height - height - inset
            width: Math.min(540, surface.width * 0.84)
            spacing: 6

            Small {
                x: clock.centered ? Math.round((clock.width - width) / 2) : 0
                text: Time.format("dddd, d MMMM")
                color: Theme.mono ? Theme.dim : Theme.accent
            }

            StyledText {
                x: clock.centered ? Math.round((clock.width - width) / 2) : 0
                text: Time.format("HH:mm")
                font.family: Theme.fontMono
                font.weight: Font.Medium
                font.pixelSize: Math.min(Theme.mono ? 56 : 92, parent.width * 0.28, surface.height * 0.16)
            }

            Row {
                x: clock.centered ? Math.round((clock.width - width) / 2) : 0
                opacity: input.text.length > 0 || Lock.checking ? 1 : 0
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
                    function onRejected() { if (!Theme.reduceMotion && !Theme.mono) shake.restart(); }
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
                    color: Theme.mono ? Theme.dim : Theme.accent
                    visible: !Lock.checking
                }
            }

            Text {
                width: parent.width
                horizontalAlignment: clock.centered ? Text.AlignHCenter : Text.AlignLeft
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: Lock.checking ? "Checking…"
                    : Lock.status !== "" ? Lock.status
                    : Lock.fingerprint === "retry" ? "Not recognized, try again."
                    : input.text.length ? "Enter to unlock · Esc to clear" : " "
                color: Lock.status !== "" || Lock.fingerprint === "retry" ? Theme.barAlert : Theme.dim
                font.family: Theme.fontMono
                font.pixelSize: Theme.fontTechnical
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
