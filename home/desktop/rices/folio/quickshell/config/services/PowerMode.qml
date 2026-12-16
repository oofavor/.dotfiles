pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Services.UPower

// System power profile (Silent / Balanced / Performance) via org.freedesktop.UPower.PowerProfiles
// backed by tlp-pd + native ACPI platform_profile.
Singleton {
    id: root

    readonly property bool available: PowerProfiles.hasPerformanceProfile
    readonly property int current: PowerProfiles.profile

    readonly property bool isSilent: current === PowerProfile.PowerSaver
    readonly property bool isBalanced: current === PowerProfile.Balanced
    readonly property bool isPerformance: current === PowerProfile.Performance

    readonly property var modes: [
        { id: PowerProfile.PowerSaver, key: "silent", name: "Silent", detail: "low-power · 2.0 GHz", icon: "eco" },
        { id: PowerProfile.Balanced, key: "balanced", name: "Balanced", detail: "balanced · boost", icon: "balance" },
        { id: PowerProfile.Performance, key: "performance", name: "Performance", detail: "performance · max", icon: "bolt" }
    ]

    readonly property var activeMode: modes.find(m => m.id === current) ?? modes[1]

    function set(profile) {
        PowerProfiles.profile = profile;
    }

    function cycle() {
        const idx = modes.findIndex(m => m.id === current);
        set(modes[(idx + 1) % modes.length].id);
    }

    function toggleSilentPerformance() {
        set(isPerformance ? PowerProfile.PowerSaver : PowerProfile.Performance);
    }

    IpcHandler {
        target: "power"

        function set(name: string): void {
            const k = name.toLowerCase();
            if (k === "silent" || k === "power-saver" || k === "saver")
                root.set(PowerProfile.PowerSaver);
            else if (k === "balanced" || k === "bal")
                root.set(PowerProfile.Balanced);
            else if (k === "performance" || k === "perf")
                root.set(PowerProfile.Performance);
        }

        function cycle(): void {
            root.cycle();
        }

        function toggle(): void {
            root.toggleSilentPerformance();
        }
    }
}
