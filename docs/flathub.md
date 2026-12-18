# Flathub submission checklist

Application ID: `io.github.yshngg.cosmic-planify`

> **Important: Flathub submission policy**
>
> Flathub's Generative AI policy prohibits AI tools or agents from opening or
> automating submission pull requests, or generating commit messages, PR
> descriptions, review comments, or replies. It also prohibits AI-generated or
> AI-assisted content in Flatpak manifests. The manifest in this repository is
> a draft reference produced during development; **a human maintainer must
> review and author the final manifest, commit messages, PR description, and
> review replies themselves** before submitting. The submission should disclose
> that the application code, documentation, and packaging were AI-assisted and
> identify the affected parts and approximate extent. The screenshot in
> `data/screenshots/main.png` is a placeholder mockup and must be replaced with
> an actual screenshot of the running app.

## Repository and release

1. Publish this repository at <https://github.com/yshngg/cosmic-planify>.
2. Ensure the default branch is public and CI is green.
3. Create the release tag after the submission commit:
   ```sh
   git tag -a v0.1.0 -m "Cosmic Planify 0.1.0"
   git push origin main v0.1.0
   ```
4. The Flatpak manifest in `build-aux/flatpak/` builds from the `v0.1.0` tag
   and the vendored Cargo sources generated with
   `flatpak-cargo-generator.py Cargo.lock -o build-aux/flatpak/cargo-sources.json`.
5. Replace `data/screenshots/main.png` with a real screenshot of the running
   COSMIC application before submitting.

## Local validation

On a machine with Flatpak tooling:

```sh
flatpak install flathub org.freedesktop.Sdk//25.08 \
  org.freedesktop.Platform//25.08 \
  org.freedesktop.Sdk.Extension.rust-stable//25.08
flatpak-builder --user --install --force-clean \
  build-dir build-aux/flatpak/io.github.yshngg.cosmic-planify.yml
flatpak run io.github.yshngg.cosmic-planify
appstreamcli validate data/io.github.yshngg.cosmic-planify.metainfo.xml
desktop-file-validate data/io.github.yshngg.cosmic-planify.desktop
```

## Submit to Flathub (manual step by the human maintainer)

Flathub accepts new applications through a pull request against
`flathub/flathub`'s `new-pr` base branch:

1. Fork `https://github.com/flathub/flathub` keeping all branches.
2. Create branch `io.github.yshngg.cosmic-planify` from `new-pr`.
3. Review and author the final manifest yourself; add it at the top level
   together with `cargo-sources.json`. Do not submit the draft manifest
   unreviewed because of the AI policy above.
4. Write your own conventional commit message (for example
   `Add io.github.yshngg.cosmic-planify`), push the branch, and open the pull
   request manually in the GitHub web interface with a human-written
   description and the required AI-disclosure.
5. Answer reviewer questions personally and wait for test builds/review.

The submission must be opened from the GitHub account `yshngg` (matching the
`io.github.yshngg` app ID). Flathub may require an authorization/verification
step from that account before accepting the app namespace.

## Sandbox permissions

The local-only release needs no network, filesystem, or session bus finish
arguments. Notifications are sent by invoking `notify-send` when available; if
a portal or notification permission is added later, update the manifest and
AppStream metadata accordingly.
