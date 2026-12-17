import QtQuick
import qs.common
import qs.services

Row {
    id: root

    property string screenName: ""

    spacing: 13

    // Active privacy / mode indicators (appear only when active).
    BarText {
        anchors.verticalCenter: parent.verticalCenter
        visible: Privacy.screen
        color: Theme.barActivity
        text: "SHARE"
        tooltip: "Screen shared" + (Privacy.apps(Privacy.screenLinks) ? " · " + Privacy.apps(Privacy.screenLinks) : "")
    }

    BarText {
        anchors.verticalCenter: parent.verticalCenter
        visible: Privacy.camera
        color: Theme.barActivity
        text: "CAM"
        tooltip: "Camera in use" + (Privacy.apps(Privacy.cameraLinks) ? " · " + Privacy.apps(Privacy.cameraLinks) : "")
    }

    BarText {
        anchors.verticalCenter: parent.verticalCenter
        visible: Privacy.mic
        link: true
        color: Audio.micMuted ? Theme.dim : Theme.barActivity
        activeColor: color
        text: Audio.micMuted ? "MIC OFF" : "MIC"
        tooltip: (Audio.micMuted ? "Microphone muted" : "Microphone live")
            + (Privacy.apps(Privacy.micLinks) ? " · " + Privacy.apps(Privacy.micLinks) : "")
        onPressed: Audio.toggleMicMute()
    }

    // Keyboard layout (always shown cleanly in calm monochrome; click switches layout).
    BarText {
        anchors.verticalCenter: parent.verticalCenter
        visible: Niri.keyboardLayouts.length > 1
        link: true
        lit: false
        text: Niri.keyboardLayout
        tooltip: Niri.keyboardLayouts[Niri.keyboardLayoutIdx] ?? ""
        onPressed: Niri.switchLayout()
    }

    BarText {
        anchors.verticalCenter: parent.verticalCenter
        visible: (Network.wifiDevice && !Network.wifiEnabled) || (!Network.active && !Network.wiredConnected)
        link: true
        color: Theme.barActivity
        text: Network.wifiDevice && !Network.wifiEnabled ? "WI-FI OFF" : "OFFLINE"
        onPressed: Panels.toggle("wifi", root.screenName)
    }

    BarText {
        anchors.verticalCenter: parent.verticalCenter
        visible: Network.vpnChecked && !Network.vpnActive && (Network.active !== null || Network.wiredConnected)
        link: true
        color: Theme.barActivity
        text: "VPN OFF"
        onPressed: Panels.open("vpn", root.screenName)
    }

    BarText {
        anchors.verticalCenter: parent.verticalCenter
        visible: Toggles.caffeine
        color: Theme.barActivity
        text: "AWAKE"
        tooltip: "Idle sleep inhibited"
    }

    // Battery link -> left-click @power in launcher, scroll brightness, right-click cycle power mode, middle-click caffeine.
    BarText {
        anchors.verticalCenter: parent.verticalCenter
        visible: Battery.available
        link: true
        lit: true
        color: Battery.critical ? Theme.barAlert : Theme.fg
        activeColor: color
        text: Math.round(Battery.percent * 100) + "%" + (Battery.charging ? "+" : "")
        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
        tooltip: Battery.status
            + (Battery.watts > 0.1 ? " · " + Battery.watts.toFixed(1) + " W" : "")
            + (Brightness.available ? "\nScroll to adjust brightness" : "")
        onPressed: mouse => {
            if (mouse.button === Qt.RightButton && PowerMode.available)
                PowerMode.cycle();
            else if (mouse.button === Qt.MiddleButton)
                Toggles.caffeine = !Toggles.caffeine;
            else
                Panels.open("power_mode", root.screenName);
        }
        onWheeled: wheel => {
            if (Brightness.available)
                Brightness.step(wheel.angleDelta.y > 0 ? 0.05 : -0.05);
        }
    }
}
