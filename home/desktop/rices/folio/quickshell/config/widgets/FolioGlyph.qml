import QtQuick
import QtQuick.Shapes
import qs.common

Shape {
    id: glyph

    required property string symbol
    property color ink: Theme.fg
    implicitWidth: 16
    implicitHeight: 16
    Accessible.ignored: true

    ShapePath {
        strokeColor: glyph.ink
        strokeWidth: 1.3
        fillColor: "transparent"
        capStyle: ShapePath.SquareCap
        joinStyle: ShapePath.MiterJoin
        PathSvg {
            path: {
                switch (glyph.symbol) {
                case "volume": return "M1 6H4L8 3V13L4 10H1Z M11 6Q13 8 11 10 M13 4Q17 8 13 12";
                case "muted": return "M1 6H4L8 3V13L4 10H1Z M11 6L15 10 M11 10L15 6";
                case "brightness": return "M5 8A3 3 0 1 0 11 8A3 3 0 1 0 5 8Z M8 1V2.5 M8 13.5V15 M1 8H2.5 M13.5 8H15 M3 3L4 4 M12 12L13 13 M3 13L4 12 M12 4L13 3";
                case "wifi": return "M1.5 5Q8 0 14.5 5 M4 8Q8 4.8 12 8 M6 11Q8 9.4 10 11 M8 13.5V14";
                case "wired": return "M2 3H14V11H2Z M8 11V14 M5 14H11";
                case "bluetooth": return "M4 4L12 11L7.5 14.5V1.5L12 5L4 12";
                case "awake": return "M1 8Q8 -2 15 8Q8 18 1 8Z M6 8A2 2 0 1 0 10 8A2 2 0 1 0 6 8Z";
                case "vpn": return "M8 1.5L14 3.5V8Q14 11.5 8 14.5Q2 11.5 2 8V3.5Z M8 6.5V9";
                case "power_sheet": return "M9 1.5L3 9H7L6.5 14.5L13 6.5H8.5Z";
                case "previous": return "M3 3V13 M13 3L6 8L13 13Z";
                case "next": return "M13 3V13 M3 3L10 8L3 13Z";
                case "play": return "M4.5 2.5L13 8L4.5 13.5Z";
                case "pause": return "M5.5 3V13 M10.5 3V13";
                default: return "";
                }
            }
        }
    }
}
