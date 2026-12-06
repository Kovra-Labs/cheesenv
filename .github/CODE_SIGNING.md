# Code signing (Windows)

CheesEnv's Windows installers are signed through the
[SignPath Foundation](https://signpath.org) open source program, so Windows
no longer shows "Unknown publisher". The certificate is issued to
**SignPath Foundation**, which Windows shows as the verified publisher; the
installer and the app keep "Kovra Labs" as publisher in their own metadata
(`bundle.publisher` in `src-tauri/tauri.conf.json`).

Until it is set up, the `sign-windows` job in
[`release.yml`](workflows/release.yml) is skipped and releases are
published unsigned, as before.

## 1. Apply

1. Read the [conditions](https://signpath.org/terms) and apply at
   [signpath.org/apply](https://signpath.org/apply) with this repository.
2. Everyone with access to SignPath or to this repository must use
   multi-factor authentication.
3. The README's **Code signing policy** section is required by the program;
   keep its team links accurate.

## 2. Configure the SignPath project

Once accepted, in SignPath:

- Create a project (for example `cheesenv`) linked to this GitHub repository
  through the GitHub trusted build system.
- Add a signing policy (for example `release-signing`) with manual approval;
  approvers are the people listed in the README.
- Use this artifact configuration. The GitHub artifact is a ZIP, so the root
  is `<zip-file>`; the product name is pinned to the project's name, as the
  program requires. Check the element and attribute names against SignPath's
  current artifact configuration reference before saving.

```xml
<?xml version="1.0" encoding="utf-8"?>
<artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
  <zip-file>
    <pe-file path="*-setup.exe" product-name="CheesEnv" max-matches="unbounded">
      <authenticode-sign />
    </pe-file>
    <msi-file path="*.msi" max-matches="unbounded">
      <authenticode-sign />
    </msi-file>
  </zip-file>
</artifact-configuration>
```

## 3. Connect the repository

In GitHub → Settings → Secrets and variables → Actions:

| Kind | Name | Value |
|---|---|---|
| Secret | `SIGNPATH_API_TOKEN` | API token of a SignPath user with submitter rights |
| Variable | `SIGNPATH_ORGANIZATION_ID` | SignPath organization ID |
| Variable | `SIGNPATH_PROJECT_SLUG` | project slug, e.g. `cheesenv` |
| Variable | `SIGNPATH_SIGNING_POLICY_SLUG` | signing policy slug, e.g. `release-signing` |

Setting `SIGNPATH_ORGANIZATION_ID` turns the job on.

## 4. Releasing

1. Push the version tag as usual (`npm version …`). The draft release is built.
2. `sign-windows` submits the installers and waits (up to 5 hours) for an
   approver to confirm the request in SignPath.
3. After signing, the job makes new updater signatures for the signed files
   (they changed, so the build's `.sig` files no longer match), replaces the
   installers on the draft and updates `latest.json`.
4. Check the signature (right-click the installer → Properties → Digital
   Signatures), then publish the draft.

If the request is rejected or times out, the job fails and the draft keeps
the unsigned installers: do not publish it; re-run the job instead.

The app inside the installer (`cheesenv.exe`) is not signed separately;
SmartScreen checks the downloaded installer.
