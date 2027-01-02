import UIKit

/// 透明空壳子控制器：满足 UITabBarController 每个 UITab 独立持有视图控制器的约束，
/// 且完全不遮挡、不截获底层全屏 WKWebView 的滚动与触控事件。
final class MM3ATransparentTabPlaceholderVC: UIViewController {
  override func loadView() {
    let view = UIView()
    view.backgroundColor = .clear
    view.isOpaque = false
    view.isUserInteractionEnabled = false
    self.view = view
  }
}

/// 透传宿主视图：仅接收 UITabBar（含 24pt 液态玻璃透镜膨出余量）与锁定拦截层的触摸，
/// 其余所有区域返回 nil，确保 100% 穿透至底层 WKWebView。
final class MM3APassthroughTabHostView: UIView {
  weak var managedTabBar: UITabBar?
  weak var lockShieldView: UIView?
  var isTabBarSuppressed = false

  override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    guard !isTabBarSuppressed,
          let tabBar = managedTabBar,
          !tabBar.isHidden,
          tabBar.alpha > 0.01
    else {
      return nil
    }

    let tabFrameInSelf = tabBar.convert(tabBar.bounds, to: self)
    guard !tabFrameInSelf.isEmpty, bounds.intersects(tabFrameInSelf) else {
      return nil
    }

    // 保留 24pt 膨出余量，保证按住拖拉时 1.45× 膨起液滴透镜越出 tabBar.bounds 仍能完整响应
    let expandedHitZone = tabFrameInSelf.insetBy(dx: -24, dy: -24)
    guard expandedHitZone.contains(point) else {
      return nil
    }

    if let shield = lockShieldView, !shield.isHidden, shield.isUserInteractionEnabled {
      // 锁定态仅拦截严格位于 tabBar 边界内的点击，绝不吞噬上方 24pt 区域的 WebView 控件事件
      return tabFrameInSelf.contains(point) ? shield : nil
    }

    let pointInBar = convert(point, to: tabBar)
    if let hit = tabBar.hitTest(pointInBar, with: event) {
      return hit
    }

    return tabFrameInSelf.contains(point) ? tabBar : nil
  }
}

@available(iOS 26.0, *)
@MainActor
final class MM3ANativeTabBarController: UITabBarController, UITabBarControllerDelegate {
  var onTabSelected: ((String) -> Void)?
  var onLockedAttempt: ((String?) -> Void)?

  private var isProgrammaticSync = false
  private var isNavigationLocked = false
  private var isModalSuppressed = false
  private var isKeyboardSuppressed = false
  private var tabLookup: [String: UITab] = [:]
  private let hostView = MM3APassthroughTabHostView()
  private let lockShieldView = UIView()

  func configureInitial(
    items: [(id: String, title: String, sfSymbol: String)],
    activeTabId: String,
    style: UIUserInterfaceStyle,
    tintColor: UIColor?,
    locked: Bool,
    hidden: Bool
  ) {
    self.delegate = self
    self.mode = .tabBar
    self.tabBarMinimizeBehavior = .never
    self.view.backgroundColor = .clear
    self.view.isOpaque = false
    self.overrideUserInterfaceStyle = style
    // 仅调整强调色与明暗模式，绝不覆写 UITabBarAppearance 背景/阴影/模糊，避免破坏系统液态玻璃管线
    self.tabBar.tintColor = tintColor

    let builtTabs = makeTabs(from: items)
    self.tabLookup = Dictionary(
      builtTabs.map { ($0.identifier, $0) },
      uniquingKeysWith: { _, latest in latest }
    )

    isProgrammaticSync = true
    self.tabs = builtTabs
    if let target = tabLookup[activeTabId] ?? builtTabs.first {
      self.selectedTab = target
    }
    isProgrammaticSync = false

    setupLockShield()
    setLocked(locked)
    setModalHidden(hidden, animated: false)
    observeKeyboard()
  }

  func installAsChild(of parentVC: UIViewController) -> UIView {
    hostView.backgroundColor = .clear
    hostView.isOpaque = false
    hostView.translatesAutoresizingMaskIntoConstraints = false
    hostView.managedTabBar = self.tabBar
    hostView.lockShieldView = lockShieldView

    parentVC.addChild(self)
    parentVC.view.addSubview(hostView)
    NSLayoutConstraint.activate([
      hostView.topAnchor.constraint(equalTo: parentVC.view.topAnchor),
      hostView.bottomAnchor.constraint(equalTo: parentVC.view.bottomAnchor),
      hostView.leadingAnchor.constraint(equalTo: parentVC.view.leadingAnchor),
      hostView.trailingAnchor.constraint(equalTo: parentVC.view.trailingAnchor),
    ])

    self.view.translatesAutoresizingMaskIntoConstraints = false
    hostView.addSubview(self.view)
    NSLayoutConstraint.activate([
      self.view.topAnchor.constraint(equalTo: hostView.topAnchor),
      self.view.bottomAnchor.constraint(equalTo: hostView.bottomAnchor),
      self.view.leadingAnchor.constraint(equalTo: hostView.leadingAnchor),
      self.view.trailingAnchor.constraint(equalTo: hostView.trailingAnchor),
    ])
    self.didMove(toParent: parentVC)
    return hostView
  }

  private func setupLockShield() {
    lockShieldView.backgroundColor = .clear
    lockShieldView.isHidden = true
    lockShieldView.isUserInteractionEnabled = false
    lockShieldView.translatesAutoresizingMaskIntoConstraints = false
    let tap = UITapGestureRecognizer(target: self, action: #selector(handleLockedTap))
    lockShieldView.addGestureRecognizer(tap)
    hostView.addSubview(lockShieldView)
    NSLayoutConstraint.activate([
      lockShieldView.leadingAnchor.constraint(equalTo: tabBar.leadingAnchor),
      lockShieldView.trailingAnchor.constraint(equalTo: tabBar.trailingAnchor),
      lockShieldView.topAnchor.constraint(equalTo: tabBar.topAnchor),
      lockShieldView.bottomAnchor.constraint(equalTo: tabBar.bottomAnchor),
    ])
  }

  @objc private func handleLockedTap() {
    onLockedAttempt?(nil)
  }

  func setActiveTab(id: String) {
    guard let target = tabLookup[id], self.selectedTab?.identifier != id else { return }
    isProgrammaticSync = true
    self.selectedTab = target
    isProgrammaticSync = false
  }

  private func makeTabs(from items: [(id: String, title: String, sfSymbol: String)]) -> [UITab] {
    var seen = Set<String>()
    var built: [UITab] = []
    built.reserveCapacity(items.count)
    for entry in items {
      guard seen.insert(entry.id).inserted else { continue }
      let image = UIImage(systemName: entry.sfSymbol)
      let tab = UITab(title: entry.title, image: image, identifier: entry.id) { _ in
        MM3ATransparentTabPlaceholderVC()
      }
      tab.preferredPlacement = .fixed
      built.append(tab)
    }
    return built
  }

  func updateTabs(_ items: [(id: String, title: String, sfSymbol: String)]) {
    let deduped: [(id: String, title: String, sfSymbol: String)] = {
      var seen = Set<String>()
      return items.filter { seen.insert($0.id).inserted }
    }()
    guard !deduped.isEmpty else { return }

    let currentIds = self.tabs.map(\.identifier)
    let newIds = deduped.map(\.id)

    if currentIds == newIds {
      // 仅标题/图标变更时原地更新，避免引用 iOS 27 专属 performBatchUpdates 并消除重排闪烁
      for item in deduped {
        if let tab = self.tabLookup[item.id] {
          tab.title = item.title
          if let image = UIImage(systemName: item.sfSymbol) {
            tab.image = image
          }
        }
      }
      return
    }

    let previousSelectedId = self.selectedTab?.identifier
    let rebuiltTabs: [UITab] = deduped.map { item in
      if let existing = self.tabLookup[item.id] {
        existing.title = item.title
        if let image = UIImage(systemName: item.sfSymbol) {
          existing.image = image
        }
        return existing
      }
      let image = UIImage(systemName: item.sfSymbol)
      let tab = UITab(title: item.title, image: image, identifier: item.id) { _ in
        MM3ATransparentTabPlaceholderVC()
      }
      tab.preferredPlacement = .fixed
      return tab
    }

    self.tabLookup = Dictionary(
      rebuiltTabs.map { ($0.identifier, $0) },
      uniquingKeysWith: { _, latest in latest }
    )
    isProgrammaticSync = true
    self.tabs = rebuiltTabs
    if let previousSelectedId, let target = self.tabLookup[previousSelectedId] {
      self.selectedTab = target
    } else if let first = rebuiltTabs.first {
      self.selectedTab = first
    }
    isProgrammaticSync = false
  }

  func setAppearance(style: UIUserInterfaceStyle, tintColor: UIColor?) {
    self.overrideUserInterfaceStyle = style
    self.tabBar.tintColor = tintColor
  }

  func setLocked(_ locked: Bool) {
    isNavigationLocked = locked
    lockShieldView.isHidden = !locked
    lockShieldView.isUserInteractionEnabled = locked
    // 降低对比度标示锁定态，并由透明拦截层杜绝透镜误滑弹回；shouldSelectTab 双保险兜底
    self.tabBar.alpha = locked ? 0.62 : 1.0
  }

  func setModalHidden(_ hidden: Bool, animated: Bool) {
    isModalSuppressed = hidden
    syncEffectiveHidden(animated: animated)
  }

  private func syncEffectiveHidden(animated: Bool) {
    let shouldHide = isModalSuppressed || isKeyboardSuppressed
    hostView.isTabBarSuppressed = shouldHide
    if self.isTabBarHidden != shouldHide {
      self.setTabBarHidden(shouldHide, animated: animated)
    }
  }

  private func observeKeyboard() {
    NotificationCenter.default.addObserver(
      self,
      selector: #selector(handleKeyboardWillShow),
      name: UIResponder.keyboardWillShowNotification,
      object: nil
    )
    NotificationCenter.default.addObserver(
      self,
      selector: #selector(handleKeyboardWillHide),
      name: UIResponder.keyboardWillHideNotification,
      object: nil
    )
  }

  @objc private func handleKeyboardWillShow() {
    isKeyboardSuppressed = true
    syncEffectiveHidden(animated: true)
  }

  @objc private func handleKeyboardWillHide() {
    isKeyboardSuppressed = false
    syncEffectiveHidden(animated: true)
  }

  // MARK: - UITabBarControllerDelegate

  func tabBarController(_ tabBarController: UITabBarController, shouldSelectTab tab: UITab) -> Bool {
    if isNavigationLocked {
      onLockedAttempt?(tab.identifier)
      return false
    }
    return true
  }

  func tabBarController(
    _ tabBarController: UITabBarController,
    didSelectTab selectedTab: UITab,
    previousTab: UITab?
  ) {
    guard !isProgrammaticSync else { return }
    onTabSelected?(selectedTab.identifier)
  }

  var measuredHeightPt: Double {
    let height = Double(tabBar.bounds.height)
    return height > 1.0 ? height : 62.0
  }

  deinit {
    NotificationCenter.default.removeObserver(self)
  }
}
