# Code signing policy

C1 Studio's Windows releases are signed two ways:

- **Microsoft Store:** Microsoft signs the MSIX package that the Store installs.
- **GitHub Releases:** the installer `C1.Studio_*_x64-setup.exe` and the app it installs
  are signed through SignPath. Free code signing provided by
  [SignPath.io](https://about.signpath.io/), certificate by
  [SignPath Foundation](https://signpath.org/).

*Status:* the SignPath application is pending. Until it is approved, the GitHub installer
is not signed yet and Windows calls its publisher unknown.

## What is signed

Only builds made by this repository's [release workflow](../.github/workflows/release.yml) on
GitHub Actions from a version tag (`vX.Y.Z`) on `main`. Nothing built on a developer's
machine is signed with these certificates. The signed files are C1 Studio's own
(`c1studio.exe` and its installer); no third-party binaries are signed.

## Team

- Committers and reviewers: [bartoszm](https://github.com/bartoszm)
- Approvers: [bartoszm](https://github.com/bartoszm)

Changes from other contributors reach `main` only through a pull request reviewed by a
committer. Each signing request is approved by hand. Everyone with these roles uses
multi-factor authentication on GitHub and SignPath.

## Privacy

C1 Studio sends nothing to other networked systems unless the user asks for it: see the
[privacy policy](PRIVACY.md) for what each feature sends, and where.
