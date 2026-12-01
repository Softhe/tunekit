# Releasing

1. Update `version` in `Cargo.toml`. It flows into the `.exe` version information.
2. Build on Windows: `cargo build --release`.
3. Sign the `.exe` (below).
4. Create a GitHub release tagged `vX.Y.Z`, attach `target\release\tunekit.exe`, and put the
   SHA-256 printed by the signing script in the release notes.

## Signing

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
