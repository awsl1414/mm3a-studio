// swift-tools-version:5.9
import PackageDescription

let package = Package(
  name: "mm3a-ios-tabbar",
  platforms: [
    .iOS(.v15)
  ],
  products: [
    .library(
      name: "mm3a-ios-tabbar",
      type: .static,
      targets: ["mm3a-ios-tabbar"]
    )
  ],
  dependencies: [
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    .target(
      name: "mm3a-ios-tabbar",
      dependencies: [
        .byName(name: "Tauri")
      ],
      path: "Sources"
    )
  ]
)
