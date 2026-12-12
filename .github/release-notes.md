Outil graphique de chiffrement / déchiffrement des **secure properties MuleSoft** — remplace le JAR
officiel `secure-properties-tool-j17.jar`, sans JVM.

### Contenu de cette version

- `encrypt-decryptR-macos-universal.zip` — application macOS universelle (Intel + Apple Silicon), à
  glisser dans `/Applications`.
- `sha256.txt` — empreinte SHA-256 de l'archive.

### Installation (macOS)

1. Télécharger et dézipper `encrypt-decryptR-macos-universal.zip`.
2. Glisser `Encrypt-decryptR.app` dans `/Applications`.
3. Au premier lancement, macOS affiche « développeur non identifié » : l'application est signée
   ad-hoc, pas notarisée par Apple. Clic droit sur l'application → **Ouvrir** → confirmer, ou
   `xattr -d com.apple.quarantine /Applications/Encrypt-decryptR.app`.

Minimum : macOS 11.0.

### Vérifier le binaire

```bash
shasum -a 256 encrypt-decryptR-macos-universal.zip   # comparer avec sha256.txt
codesign --verify --verbose=2 Encrypt-decryptR.app   # signature ad-hoc valide
lipo -archs Encrypt-decryptR.app/Contents/MacOS/encrypt-decryptR  # x86_64 arm64
```

### Compatibilité

AES-128/192/256 en mode CBC, IV dérivé de la clé (comportement par défaut de Mule) ou IV aléatoire
(`--use-random-iv`). Les valeurs produites sont déchiffrables par Mule et inversement. Détail du
comportement et limites connues : `documentation/02-specifications-iteration-1.md` du dépôt.

Le binaire est compilé par GitHub Actions sur les deux architectures, à partir du code source poussé
sur ce dépôt.
