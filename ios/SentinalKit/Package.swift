// swift-tools-version: 6.0
// SentinalKit: wire types and screen logic for the native Sentinal app.
// No UI and no network here, so `swift test` runs on a Mac without a simulator.

import PackageDescription

let package = Package(
    name: "SentinalKit",
    platforms: [.iOS(.v18), .macOS(.v15)],
    products: [
        .library(name: "SentinalKit", targets: ["SentinalKit"]),
    ],
    targets: [
        .target(name: "SentinalKit"),
        .testTarget(name: "SentinalKitTests", dependencies: ["SentinalKit"]),
    ]
)
