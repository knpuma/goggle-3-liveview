// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Goggles3Mac",
    platforms: [.macOS(.v14)],
    products: [
        .executable(name: "goggles-usb", targets: ["GogglesUSB"]),
        .executable(name: "goggles-rndis-probe", targets: ["GogglesRNDISProbe"]),
        .executable(name: "Goggles3Mac", targets: ["Goggles3Mac"])
    ],
    targets: [
        .systemLibrary(name: "StudioPixels", path: "Native"),
        .target(name: "GogglesUSBSupport"),
        .target(name: "MultiCore", path: "Multi/Sources/MultiCore"),
        .testTarget(name: "MultiCoreTests", dependencies: ["MultiCore"], path: "Multi/Tests/MultiCoreTests"),
        .testTarget(name: "LiveViewTests", dependencies: ["Goggles3Mac"]),
        .executableTarget(
            name: "GogglesUSB",
            dependencies: ["GogglesUSBSupport"]
        ),
        .executableTarget(
            name: "GogglesRNDISProbe",
            linkerSettings: [
                .linkedFramework("IOKit"),
                .linkedFramework("CoreFoundation")
            ]
        ),
        .executableTarget(
            name: "Goggles3Mac",
            dependencies: ["GogglesUSBSupport", "MultiCore", "StudioPixels"]
        ),
        .testTarget(
            name: "GogglesUSBSupportTests",
            dependencies: ["GogglesUSBSupport"]
        )
    ]
)
