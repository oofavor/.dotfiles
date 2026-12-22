import QtQuick
import Quickshell

// One ordered-dither print. Keep integer texels on high-DPI displays and
// crop only the headlands; do not stretch the moon or animate while idle.
Image {
    source: Quickshell.shellPath("widgets/Tide.png")
    fillMode: Image.PreserveAspectCrop
    readonly property real pixelScale: Math.max(width / 1600, height / 800) * Screen.devicePixelRatio
    smooth: Math.abs(pixelScale - Math.round(pixelScale)) > 0.001
    mipmap: pixelScale < 1
    horizontalAlignment: Image.AlignHCenter
    verticalAlignment: Image.AlignVCenter
}
