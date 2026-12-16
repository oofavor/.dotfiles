import QtQuick
import QtQuick.Layouts
import qs.services
import qs.widgets

ColumnLayout {
    id: root
    signal selected()
    spacing: 6
    Small { text: "Refresh rate"; lit: false; Layout.bottomMargin: 8 }
    Repeater {
        model: [0, ...Display.rates]
        CurtainChoice {
            required property int modelData
            chosen: Display.choice === modelData
            text: modelData ? Display.hz(modelData) + " Hz" : "Auto"
            tooltip: !modelData && chosen ? Display.hz(Display.activeRate) + " Hz" : ""
            onPressed: {
                Display.setChoice(modelData);
                root.selected();
            }
        }
    }
}
