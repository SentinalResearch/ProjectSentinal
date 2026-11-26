// swift-tools-version: 6.0
import PackageDescription

/// What the Sentinal Mac and iPhone apps share: the wire types, the daemon
/// client, the live store, run grouping (`SentinalKit`) and the SwiftUI views
/// both apps show (`SentinalUI`). No third-party dependencies.
let package = Package(
    name: "SentinalKit",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [
        .library(name: "SentinalKit", targets: ["SentinalKit"]),
        .library(name: "SentinalUI", targets: ["SentinalUI"]),
    ],
    targets: [
        .target(name: "SentinalKit"),
        .target(name: "SentinalUI", dependencies: ["SentinalKit"]),
        // `Fixtures/` links to the daemon's own contract fixtures in
        // `crates/protocol/tests/fixtures/`, so the Swift types cannot drift.
        .testTarget(
            name: "SentinalKitTests",
            dependencies: ["SentinalKit"],
            resources: [.copy("Fixtures")]
        ),
    ]
)
