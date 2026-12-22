pragma ComponentBehavior: Bound

import QtQuick
import qs.common
import qs.services

Item {
    id: controls
    required property Item face
    readonly property var deck: face.holder
    readonly property var notice: face.notice
    readonly property bool reply: notice?.hasInlineReply ?? false
    readonly property var buttons: {
        if (!notice) return [];
        if (deck.editing) return [{label: "Send", cmd: "send"}, {label: "Cancel", cmd: "cancel"}];
        let list = reply ? [{label: "Reply", cmd: "reply"}] : [];
        for (const action of face.actions.slice(0, reply ? 1 : 2)) list.push({label: action.text, action});
        return list;
    }
    Connections {
        target: controls.deck
        function onEditingChanged() {
            if (controls.deck.editing) Qt.callLater(() => { if (controls.deck.editing) draft.forceActiveFocus(); });
            else draft.clear();
        }
    }
    function run(button) {
        if (!notice || deck.exiting || Notifs.previewsSuppressed) return;
        if (button.action) { deck.activate(face.entry, button.action); return; }
        switch (button.cmd) {
        case "close": deck.dismissPreview(); break;
        case "reply": deck.editReply(); break;
        case "cancel": deck.cancelReply(); break;
        case "send": {
            const text = draft.text.trim();
            if (!reply || !deck.editing || !text) return;
            const target = notice;
            deck.cancelReply();
            deck.dismissPreview();
            target.sendInlineReply(text);
            break;
        }
        }
    }

    component Button: Rectangle {
        id: button
        required property var spec
        readonly property bool close: spec.cmd === "close"
        height: 28
        radius: Theme.mono ? Theme.radiusSm : close ? 14 : 8
        color: tap.pressed ? "#50505b" : tap.containsMouse ? "#40404a" : close ? "transparent" : Theme.mono ? Theme.outline : "#303038"
        border.color: close ? "transparent" : "#1ae6e4ff"
        Behavior on color { enabled: !controls.deck.reduced; ColorAnimation { duration: 90 } }
        Accessible.name: spec.description ?? spec.label
        Accessible.role: Accessible.Button
        Accessible.ignored: !enabled
        Accessible.onPressAction: if (enabled) controls.run(spec)
        Text {
            anchors.centerIn: parent
            width: parent.width - (button.close ? 0 : 10)
            text: button.spec.label
            textFormat: Text.PlainText
            horizontalAlignment: Text.AlignHCenter
            elide: Text.ElideRight
            font.family: Theme.fontSans
            font.pixelSize: button.close ? 19 : 12
            font.weight: Font.Medium
            color: Theme.mono ? (button.enabled ? Theme.textStrong : Theme.dim) : !button.enabled ? "#9998a3" : button.spec.cmd === "reply" || button.spec.cmd === "send" ? "#d3cef4" : "#efeff2"
        }
        MouseArea {
            id: tap
            anchors.fill: parent
            cursorShape: Qt.PointingHandCursor
            hoverEnabled: true
            property var pressedEntry: null
            onPressed: pressedEntry = controls.face.entry
            onCanceled: pressedEntry = null
            onClicked: {
                const valid = pressedEntry && pressedEntry === controls.face.entry;
                pressedEntry = null;
                if (valid) controls.run(button.spec);
            }
        }
    }
    Button {
        x: parent.width - 37; y: controls.face.textTop - 4; width: 28
        spec: ({label: "×", description: "Hide preview", cmd: "close"})
        opacity: controls.deck.inspecting ? 1 : 0
        enabled: opacity > 0.8
    }
    Row {
        id: toolbar
        x: 16; y: controls.height - 40
        spacing: 5
        opacity: controls.deck.actionSpace ? Math.max(0, Math.min(1, 1 - (controls.deck.targetExtra - controls.deck.extension) / 32)) : 0
        enabled: opacity > 0.95
        readonly property int room: controls.width - 32 - spacing * (controls.buttons.length - 1)
        readonly property int fixed: controls.buttons.reduce((n, b) => n + (b.action ? 0 : controls.sizeOf(b)), 0)
        readonly property int flexible: controls.buttons.filter(b => b.action).length
        Rectangle {
            visible: controls.deck.editing
            width: toolbar.room - toolbar.fixed - toolbar.spacing
            height: 28; radius: Theme.mono ? Theme.radiusSm : 8
            color: Theme.mono ? Theme.bgAlt : "#15151b"; border.color: Theme.mono ? Theme.dim : "#a699e0"
            TextInput {
                id: draft
                anchors.fill: parent
                anchors.margins: 6
                clip: true
                font.family: Theme.fontSans; font.pixelSize: 13
                color: "white"; selectionColor: Theme.mono ? Theme.outline : "#655d84"
                maximumLength: 2048
                Accessible.name: "Reply to " + controls.face.sender
                onAccepted: controls.run({cmd: "send"})
                Keys.onEscapePressed: controls.deck.cancelReply()
                Text {
                    anchors.fill: parent
                    visible: !draft.text && !draft.preeditText
                    color: "#b0afb9"; font: draft.font
                    text: controls.notice?.inlineReplyPlaceholder || "Write a reply…"
                    textFormat: Text.PlainText; elide: Text.ElideRight
                }
            }
        }
        Repeater {
            model: controls.buttons
            Button {
                required property var modelData
                spec: modelData
                width: spec.action ? Math.min(controls.sizeOf(spec), Math.floor((toolbar.room - toolbar.fixed) / Math.max(1, toolbar.flexible))) : controls.sizeOf(spec)
                enabled: spec.cmd !== "send" || draft.text.trim().length > 0
            }
        }
    }
    FontMetrics { id: metrics; font.family: Theme.fontSans; font.pixelSize: 12; font.weight: Font.Medium }
    function sizeOf(spec) { return Math.max(28, Math.ceil(metrics.advanceWidth(spec.label)) + 18); }
}
