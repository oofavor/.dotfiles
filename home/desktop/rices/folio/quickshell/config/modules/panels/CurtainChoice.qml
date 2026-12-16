import QtQuick
import QtQuick.Layouts
import qs.common
import qs.widgets

Small {
    required property bool chosen
    Layout.preferredHeight: font.pixelSize + 8
    link: true
    color: chosen ? Theme.accent : hovered || activeFocus ? Theme.fg : Theme.dim
    Accessible.role: Accessible.RadioButton
    Accessible.checked: chosen
    font.family: Theme.fontSerif
    font.pixelSize: 22
    font.capitalization: Font.MixedCase
    font.italic: chosen
}
