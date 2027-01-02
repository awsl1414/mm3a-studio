import SwiftRs
import Tauri
import UIKit

private struct TabItemArg: Decodable {
  let id: String
  let title: String
  let sfSymbol: String
}

private struct ConfigureArgs: Decodable {
  let items: [TabItemArg]
  let activeTab: String
  let userInterfaceStyle: String
  let tintHex: String?
  let locked: Bool
  let hidden: Bool
}

private struct SetActiveTabArgs: Decodable {
  let tabId: String
}

private struct UpdateTabsArgs: Decodable {
  let items: [TabItemArg]
}

private struct SetAppearanceArgs: Decodable {
  let userInterfaceStyle: String
  let tintHex: String?
}

private struct SetLockedArgs: Decodable {
  let locked: Bool
}

private struct SetHiddenArgs: Decodable {
  let hidden: Bool
  let animated: Bool
}

private struct CapabilitiesPayload: Encodable {
  let available: Bool
  let active: Bool
  let osMajorVersion: Int
  let heightPt: Double
  let backend: String
}

final class IosTabBarPlugin: Plugin {
  @MainActor
  private var controllerBox: AnyObject?

  private func parseStyle(_ raw: String) -> UIUserInterfaceStyle {
    switch raw {
    case "dark":
      return .dark
    case "light":
      return .light
    default:
      return .unspecified
    }
  }

  private func parseHexColor(_ raw: String?) -> UIColor? {
    guard let hex = raw?.trimmingCharacters(in: .whitespacesAndNewlines),
          hex.hasPrefix("#"),
          hex.count == 7,
          let rgb = UInt32(hex.dropFirst(), radix: 16)
    else {
      return nil
    }
    return UIColor(
      red: CGFloat((rgb >> 16) & 0xFF) / 255.0,
      green: CGFloat((rgb >> 8) & 0xFF) / 255.0,
      blue: CGFloat(rgb & 0xFF) / 255.0,
      alpha: 1.0
    )
  }

  private func hasUniqueIds(_ items: [TabItemArg]) -> Bool {
    var seen = Set<String>()
    seen.reserveCapacity(items.count)
    for item in items {
      if !seen.insert(item.id).inserted {
        return false
      }
    }
    return true
  }

  @MainActor
  private func isSupportedRuntime() -> Bool {
    guard #available(iOS 26.0, *) else { return false }
    // iPhone 上 UITabBarController 原生胶囊居底；iPad Regular 宽屏居顶会与 MobileHeader 冲突，稳妥回退 Web 底栏
    return UIDevice.current.userInterfaceIdiom == .phone
  }

  @MainActor
  private func currentCapabilities() -> CapabilitiesPayload {
    let major = ProcessInfo.processInfo.operatingSystemVersion.majorVersion
    guard isSupportedRuntime(), #available(iOS 26.0, *) else {
      return CapabilitiesPayload(
        available: false,
        active: false,
        osMajorVersion: major,
        heightPt: 0,
        backend: "none"
      )
    }
    let controller = controllerBox as? MM3ANativeTabBarController
    return CapabilitiesPayload(
      available: true,
      active: controller != nil,
      osMajorVersion: major,
      heightPt: controller?.measuredHeightPt ?? 62.0,
      backend: "uikit-tabbar-controller-ios26"
    )
  }

  @objc public func getCapabilities(_ invoke: Invoke) {
    DispatchQueue.main.async {
      MainActor.assumeIsolated {
        invoke.resolve(self.currentCapabilities())
      }
    }
  }

  @objc public func configure(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(ConfigureArgs.self)
    guard !args.items.isEmpty else {
      invoke.reject("configure requires at least one tab item")
      return
    }
    guard hasUniqueIds(args.items) else {
      invoke.reject("configure requires unique tab item ids")
      return
    }
    DispatchQueue.main.async {
      MainActor.assumeIsolated {
        guard self.isSupportedRuntime(), #available(iOS 26.0, *) else {
          invoke.resolve(self.currentCapabilities())
          return
        }
        guard let hostVC = self.manager.viewController else {
          invoke.reject("TaoUIViewController is not ready yet")
          return
        }

        let tuples = args.items.map { ($0.id, $0.title, $0.sfSymbol) }
        let style = self.parseStyle(args.userInterfaceStyle)
        let tint = self.parseHexColor(args.tintHex)

        if let existing = self.controllerBox as? MM3ANativeTabBarController {
          existing.updateTabs(tuples)
          existing.setActiveTab(id: args.activeTab)
          existing.setAppearance(style: style, tintColor: tint)
          existing.setLocked(args.locked)
          existing.setModalHidden(args.hidden, animated: false)
          hostVC.view.layoutIfNeeded()
          existing.view.layoutIfNeeded()
        } else {
          let ctrl = MM3ANativeTabBarController()
          ctrl.onTabSelected = { [weak self] tabId in
            self?.trigger("tabSelected", data: ["tabId": tabId])
          }
          ctrl.onLockedAttempt = { [weak self] attemptedId in
            var data: JSObject = [:]
            if let attemptedId {
              data["attemptedTabId"] = attemptedId
            }
            self?.trigger("lockedAttempt", data: data)
          }
          _ = ctrl.installAsChild(of: hostVC)
          ctrl.configureInitial(
            items: tuples,
            activeTabId: args.activeTab,
            style: style,
            tintColor: tint,
            locked: args.locked,
            hidden: args.hidden
          )
          // 触发首帧 AutoLayout，确保 configure 返回的 measuredHeightPt 为真实布局高度而非 62pt 兜底值
          hostVC.view.layoutIfNeeded()
          ctrl.view.layoutIfNeeded()
          self.controllerBox = ctrl
        }
        invoke.resolve(self.currentCapabilities())
      }
    }
  }

  @objc public func setActiveTab(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SetActiveTabArgs.self)
    DispatchQueue.main.async {
      MainActor.assumeIsolated {
        if #available(iOS 26.0, *), let ctrl = self.controllerBox as? MM3ANativeTabBarController {
          ctrl.setActiveTab(id: args.tabId)
        }
        invoke.resolve()
      }
    }
  }

  @objc public func updateTabs(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(UpdateTabsArgs.self)
    guard !args.items.isEmpty else {
      invoke.reject("updateTabs requires at least one tab item")
      return
    }
    guard hasUniqueIds(args.items) else {
      invoke.reject("updateTabs requires unique tab item ids")
      return
    }
    DispatchQueue.main.async {
      MainActor.assumeIsolated {
        if #available(iOS 26.0, *), let ctrl = self.controllerBox as? MM3ANativeTabBarController {
          ctrl.updateTabs(args.items.map { ($0.id, $0.title, $0.sfSymbol) })
        }
        invoke.resolve()
      }
    }
  }

  @objc public func setLabels(_ invoke: Invoke) throws {
    try updateTabs(invoke)
  }

  @objc public func setAppearance(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SetAppearanceArgs.self)
    DispatchQueue.main.async {
      MainActor.assumeIsolated {
        if #available(iOS 26.0, *), let ctrl = self.controllerBox as? MM3ANativeTabBarController {
          ctrl.setAppearance(
            style: self.parseStyle(args.userInterfaceStyle),
            tintColor: self.parseHexColor(args.tintHex)
          )
        }
        invoke.resolve()
      }
    }
  }

  @objc public func setLocked(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SetLockedArgs.self)
    DispatchQueue.main.async {
      MainActor.assumeIsolated {
        if #available(iOS 26.0, *), let ctrl = self.controllerBox as? MM3ANativeTabBarController {
          ctrl.setLocked(args.locked)
        }
        invoke.resolve()
      }
    }
  }

  @objc public func setHidden(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SetHiddenArgs.self)
    DispatchQueue.main.async {
      MainActor.assumeIsolated {
        if #available(iOS 26.0, *), let ctrl = self.controllerBox as? MM3ANativeTabBarController {
          ctrl.setModalHidden(args.hidden, animated: args.animated)
        }
        invoke.resolve()
      }
    }
  }
}

@_cdecl("init_plugin_mm3a_ios_tabbar")
public func initPlugin() -> Plugin {
  return IosTabBarPlugin()
}
