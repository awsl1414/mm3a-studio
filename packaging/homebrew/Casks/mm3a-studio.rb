cask "mm3a-studio" do
  version "0.1.0"
  sha256 "5d2534df7e32a32bc5b7febfa2f5b4b3bd5dd511ca1e68195086dfa187a89271"

  url "https://github.com/awsl1414/mm3a-studio/releases/download/v#{version}/MM3A-Studio-v#{version}-aarch64.dmg"
  name "MM3A Studio"
  desc "Desktop controller and firmware workbench for MOONDROP MM3A speakers"
  homepage "https://github.com/awsl1414/mm3a-studio"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on arch: :arm64
  depends_on macos: :sonoma

  app "MM3A Studio.app"

  zap trash: [
    "~/Library/Application Support/com.mm3a.studio",
    "~/Library/Caches/com.mm3a.studio",
    "~/Library/Preferences/com.mm3a.studio.plist",
    "~/Library/Saved Application State/com.mm3a.studio.savedState",
    "~/Library/WebKit/com.mm3a.studio",
  ]

  caveats <<~EOS
    MM3A Studio is currently ad-hoc signed and not Apple notarized.
    If macOS Gatekeeper blocks the first launch, run:
      xattr -cr "/Applications/MM3A Studio.app"
  EOS
end
