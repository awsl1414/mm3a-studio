class Mm3aCli < Formula
  desc "CLI and local daemon for MOONDROP MM3A speakers"
  homepage "https://github.com/awsl1414/mm3a-studio"
  license "MIT"

  livecheck do
    url :homepage
    strategy :github_latest
  end

  on_macos do
    on_arm do
      url "https://github.com/awsl1414/mm3a-studio/releases/download/v0.1.0/mm3a-cli-v0.1.0-macos-aarch64.tar.gz"
      sha256 "9586c9e28a6334634ce2a4d9dda838a8ef8c4fd1486ba9c00508595c89b1af41"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/awsl1414/mm3a-studio/releases/download/v0.1.0/mm3a-cli-v0.1.0-linux-x86_64.tar.gz"
      sha256 "b34a23029d155cdc3db54c98d2a00d6642a4c4ecb3d2e93778890b95b0661ee7"
    end
  end

  def install
    bin.install "mm3a-cli"
    bin.install "mm3a-daemon" if File.exist?("mm3a-daemon")
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/mm3a-cli --version")
    assert_match version.to_s, shell_output("#{bin}/mm3a-daemon --version") if (bin/"mm3a-daemon").exist?
  end
end
