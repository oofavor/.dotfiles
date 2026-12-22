pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Services.UPower

// System power profile (Silent / Balanced / Performance) via org.freedesktop.UPower.PowerProfiles
// backed by tlp-pd + native ACPI platform_profile.
Singleton {
    id: root

    readonly property bool available: PowerProfiles.hasPerformanceProfile
    readonly property int current: PowerProfiles.profile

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
}
