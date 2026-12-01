# Releasing

Releases are built by GitHub Actions (`.github/workflows/release.yml`), not on a personal machine,
so anyone can trace a download back to the commit it was built from.

1. Update `version` in `Cargo.toml` (it flows into the `.exe` version information) and merge
   that to `main`.
2. Create and push a signed tag that matches it:

   ```
   git tag -s v0.2.0 -m "TuneKit 0.2.0"
   git push origin v0.2.0
   ```

The workflow then:

1. checks that the tag matches `Cargo.toml`, runs the tests and builds `tunekit.exe`;
2. has SignPath sign it, if SignPath is set up (below);
3. records a signed build-provenance attestation for the `.exe` (public repositories only);
4. publishes a GitHub release with the `.exe`, a `.sha256` file and notes that list the hash,
   say whether the file is signed, and are followed by the generated changelog.

Anyone can check that a downloaded `.exe` came from this workflow:

```
gh attestation verify tunekit.exe --repo Softhe/tunekit
```

## Signing with SignPath (free for open source)

[SignPath Foundation](https://signpath.org) signs open-source releases for free, with a
certificate issued to SignPath Foundation (that's the publisher Windows shows). The signing runs
inside the release workflow, so the build that's signed is the one CI made from the tagged commit.

1. Apply at [signpath.org](https://signpath.org) once the repository is public. They look for an
   OSI-approved license (MIT is fine), an active project and releases built in CI.
2. After approval, in SignPath: create a project with the slug `tunekit`, link it to this GitHub
   repository as a trusted build system, and add an artifact configuration that signs
   `tunekit.exe` (the uploaded artifact is a zip containing it). Note the signing policy slug
   (normally `release-signing`).
3. In GitHub: **Settings → Secrets and variables → Actions**
   - Secret `SIGNPATH_API_TOKEN`: an API token of a SignPath user that can submit signing requests.
   - Variable `SIGNPATH_ORGANIZATION_ID`: your SignPath organization ID.
   - Variables `SIGNPATH_PROJECT_SLUG` and `SIGNPATH_POLICY_SLUG`, only if yours differ from
     `tunekit` and `release-signing`.

Setting `SIGNPATH_ORGANIZATION_ID` turns signing on; without it, releases are published unsigned.
SignPath's policy may also require manual approval of each signing request in their web app.

## Signing locally with your own certificate

Signing puts your name on the `.exe` as its publisher and lets Windows check that it hasn't been
changed. `scripts/sign.ps1` signs with SHA-256, adds an RFC 3161 timestamp (so the signature stays
valid after the certificate expires) and verifies the result.

### What signing does and doesn't do for SmartScreen

SmartScreen decides by reputation, and reputation belongs to the signing certificate. A signed
file from a new certificate can still show "Windows protected your PC" until enough people have
downloaded and run it without problems. After that, every release signed with the same
certificate starts out trusted. An unsigned file has to earn reputation again with every new
build, because its reputation is tied to its hash.

A self-signed certificate doesn't help: other computers don't trust it, so they treat the file as
unsigned. EV certificates no longer skip the reputation period either.

### Getting a certificate

| Option | Notes |
|---|---|
| [Certum Open Source Code Signing](https://shop.certum.eu/open-source-code-signing-code.html) | For open-source developers, issued to an individual. Inexpensive. Cloud key (SimplySign) or a card reader. Works with the store method below. |
| A commercial OV certificate (Certum, SSL.com, Sectigo…) | Issued to an individual or a company after identity checks. The key must be on a hardware token or in a cloud HSM. |
| [Azure Artifact Signing](https://learn.microsoft.com/azure/artifact-signing/quickstart) (formerly Trusted Signing) | Monthly subscription. Individual identity validation is limited to the US and Canada; organizations from more regions qualify. Check the current eligibility before signing up. |

Since February 2026 a code signing certificate is valid for at most 459 days, so plan to renew
yearly. Renewing with the same identity keeps the publisher name, but reputation is built per
certificate.

### Certificate in the Windows certificate store

Hardware tokens and cloud services such as SimplySign make the certificate appear in your
personal store while connected. Find its thumbprint:

```powershell
Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Format-List Subject, Thumbprint, NotAfter
```

Then sign:

```powershell
pwsh scripts/sign.ps1 -Thumbprint <thumbprint>
```

The default timestamp server is Certum's; pass `-TimestampUrl` to use your CA's.

### Azure Artifact Signing

Install the Artifact Signing client tools (they provide `Azure.CodeSigning.Dlib.dll`), create a
`metadata.json` with your endpoint, account and certificate profile, and sign in with `az login`:

```powershell
pwsh scripts/sign.ps1 -Dlib <path>\Azure.CodeSigning.Dlib.dll -Metadata .\metadata.json
```

Don't commit `metadata.json` or any key material.
