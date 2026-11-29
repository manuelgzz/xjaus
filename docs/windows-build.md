# Windows build in CI

XJAUS builds its x64 Windows NSIS and MSI installers by cross-compiling the Rust sidecar from Linux, then packaging the Electron desktop app. The CI runner installs MinGW, Wine's 32-bit and 64-bit runtime, and Xvfb for the MSI tools.

The workflow is [windows-build.yml](../.github/workflows/windows-build.yml). It produces unsigned installers for evaluation; a successful cross-build is not native Windows install or streaming validation.
