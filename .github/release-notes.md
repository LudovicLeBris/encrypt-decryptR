Outil graphique de chiffrement / déchiffrement des **secure properties MuleSoft** — remplace le JAR
officiel `secure-properties-tool-j17.jar`, sans JVM.

### Contenu de cette version

| Plateforme | Archive |
|---|---|
| macOS (universel Intel + Apple Silicon) | `encrypt-decryptR-macos-universal.zip` |
| Windows x64 | `encrypt-decryptR-windows-x86_64.zip` |
| Linux x86_64 | `encrypt-decryptR-linux-x86_64.tar.gz` |
| — | `SHA256SUMS` (empreintes des trois archives) |

### Installation

**macOS** — dézipper, glisser `Encrypt-decryptR.app` dans `/Applications`. Minimum macOS 11.
Au premier lancement, macOS affiche « développeur non identifié » (application signée ad-hoc, pas
notarisée) : clic droit sur l'application → **Ouvrir** → confirmer, ou
`xattr -d com.apple.quarantine /Applications/Encrypt-decryptR.app`.

**Windows** — dézipper, lancer `encrypt-decryptR.exe`. SmartScreen affiche « Windows a protégé votre
PC » : **Informations complémentaires** → **Exécuter quand même** (exécutable non signé).

**Linux** — `tar -xzf encrypt-decryptR-linux-x86_64.tar.gz` puis `./encrypt-decryptR`. Requiert glibc
2.35 ou plus, et un serveur X11 ou Wayland.

### Vérifier le téléchargement

```bash
sha256sum -c SHA256SUMS        # Linux
shasum -a 256 -c SHA256SUMS    # macOS
certutil -hashfile <archive> SHA256   # Windows
```

### Compatibilité

AES-128/192/256 en mode CBC, IV dérivé de la clé (comportement par défaut de Mule) ou IV aléatoire
(`--use-random-iv`). Les valeurs produites sont déchiffrables par Mule et inversement. Détail du
comportement et limites connues : `documentation/02-specifications-iteration-1.md` du dépôt.

Les trois binaires sont compilés par GitHub Actions sur des runners natifs, à partir du code source
poussé sur ce dépôt.
