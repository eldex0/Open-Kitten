# CODEX — état d'Open Kitten

Mis à jour le 2026-12-02, sur `89258a8`. Ce fichier dit ce qui est fait, ce
qui reste et comment vérifier. Il ne remplace ni `README.md` (usage) ni
`docs/` (contrats).

## En un regard

La version Windows 1.0.0 est disponible en ZIP portable et en installateur.
Validation locale sur Windows x64 : 180 tests Rust, 9 tests de recherche, 18
contrôles intégrés, démarrage standard et privé avec vérification du chargement
des deux vues. Le cycle d'installation, de réinstallation et de désinstallation
a été testé dans un dossier temporaire avec espaces et accents. La
désinstallation a préservé le profil et un fichier étranger à l'installation.

| Question | Réponse courte | Détail |
|---|---|---|
| Le navigateur est-il en Rust ? | Oui, `native/rust/` (≈14 000 lignes) | le shell C++/Qt existe encore, voir reste 2 |
| A-t-il son propre moteur ? | Oui, `kitten-engine`, utilisé pour la lecture isolée, la politique d'URL et l'aperçu Win32 | les onglets interactifs passent par WebView2 |
| A-t-il son propre installeur ? | Oui, `kitten-setup`, sans outil externe | non signé, voir reste 5 |
| La barre de titre Windows est-elle là ? | Non, le navigateur dessine la sienne | pas de menu d'aimantage, voir reste 4 |
| Quelle palette ? | celle de kittencode.net | `#0b0c1a`, `#9164ed`, `#c6b0ff`, `#ffb567`, `#a4ffdc` |

## Ce qui est fait

### Le shell (`kitten-shell`)

- Fenêtre Win32 + WebView2, onglets (épingler, glisser-réordonner, menu
  contextuel), barre d'adresse avec complétions, favoris, historique,
  téléchargements persistés (`downloads.json`), fenêtres privées, session
  restaurée, recherche dans la page, zoom, raccourcis clavier, menus natifs.
- Bouclier par onglet : hôtes de pistage refusés, paramètres `utm_*` et
  semblables retirés, redirections HTTPS→HTTP refusées.
- Lecture isolée (`Ctrl+E`) : `kitten-engine` analyse le document, le nettoie et
  `reader_html` ne ré-émet que du balisage sûr.
- Barre de titre maison : `WS_CAPTION` retiré, `WS_THICKFRAME` gardé (redimensionnement,
  aimantage, ombre), boutons réduire/agrandir/fermer dans la barre d'onglets,
  déplacement par la bande d'onglets. Échappatoire
  `OPEN_KITTEN_NATIVE_FRAME=1`.
- Palette et style de `kittencode.net` appliqués à la barre et à toutes les
  pages internes : fond dégradé violet/turquoise, surbrillance en verre,
  pastilles, titres en dégradé, Geist avec repli système.

### Le moteur (`kitten-engine`)

- `html.rs` : analyseur tolérant, arbre pré-ordre, limite 50 000 nœuds / 256 de
  profondeur.
- `css.rs` : sélecteurs (type, `.classe`, `#id`, descendants), `border`,
  valeurs multiples, unités `px/%/em/rem/vw/vh`, at-rules sautées.
- `layout.rs` : boîtes bloc et inline, marges fusionnées une fois, `padding`
  droit, largeur des images, limite de largeur.
- `font.rs` : bitmap 5×7, accents repliés sur la lettre de base.
- `paint.rs` : `Canvas` RGBA, couleurs CSS, fond, bordures, texte, lignes ;
  PNG compressé avec `miniz_oxide`.
- `url_policy.rs` : `is_safe_web_url`, partagé avec le shell.
- `presenter.rs` (dans le shell) : `Canvas` → DIB haut→bas / bas→haut.

### L'installeur (`kitten-setup`)

- Rust pur, aucun outil externe, 2,5 Mo, charge utile embarquée (2,1 Mio :
  navigateur + `WebView2Loader.dll`).
- Installe dans `%LOCALAPPDATA%\Programs\OpenKitten`, raccourci Menu Démarrer,
  entrée HKCU de désinstallation.
- `--check` imprime le plan sans rien écrire, `--uninstall` défait tout,
  `--dir <chemin>` change la cible.
- `packaging/build-rust.ps1` produit `release/OpenKitten-1.0.0-portable.zip` et
  `release/OpenKitten-1.0.0-setup.exe` ; Inno Setup n'est plus qu'une option
  (avertissement, plus d'échec).

### Corrections

Sept bugs corrigés : parent peint sur ses enfants, double marge, lignes vides,
texte sur bordure, puces débordantes, `@media` qui fuyait dans la cascade,
allocation `Canvas` non bornée.

### Vérifications

| Commande | Résultat |
|---|---|
| `cargo test --workspace` | 179 tests, 0 échec (26 moteur, 3 sécurité, 5 installeur, 145 shell) |
| `cargo test --manifest-path kitten-search-rs/Cargo.toml` | 9 tests, 0 échec |
| `cargo build --release --manifest-path native/rust/kitten-shell/Cargo.toml --bin open-kitten` | OK |
| `open-kitten.exe --self-test` | `18 of 18 checks passed`, exit 0, WebView2 158.0.4370.45 |
| `cargo clippy --workspace --all-targets` | aucun avertissement nouveau (style préexistant seulement) |
| `kitten-setup.exe --check` | `embedded payload, 2 file(s), 2.1 MiB`, rien écrit |

Non vérifié : l'interface à l'écran (pas de fenêtre observable ici), les
smoke tests `--ui-smoke-test` / `--private-smoke-test`, et l'installation
réelle (elle écrit dans le registre et AppData).

## Ce qui reste

Mise à jour après le chantier 2.1.0. Les résultats chiffrés ci-dessus décrivent
le point de départ. Le build C++/Qt est accessible par
`-DOPEN_KITTEN_BUILD_LEGACY=ON`. La CI et le script de distribution vérifient
aussi l'installeur et la distribution teste séparément `kitten-search-rs`.

### 1. Brancher le moteur dans la fenêtre — le vrai travail

`--engine` affiche un aperçu Win32 autonome de l'accueil avec
`kitten_engine::render_document` et `StretchDIBits`. `--engine-render=<png>`
exporte l'image. Le navigateur interactif continue d'utiliser WebView2.

Chemin proposé, du plus sûr au plus risqué :

1. Comparer l'aperçu avec la page WebView2.
2. Intégrer le rendu interactif à un onglet de diagnostic.
3. Étendre page par page après validation de la parité.

### 2. Le shell C++/Qt legacy

Sources conservées sous `native/` pour référence. Le build CMake par défaut
redirige vers Cargo. Le build historique reste disponible à la demande.

### 3. Limites connues du moteur

Pas de flexbox ni de grid ; pas de décodeur d'image (boîte de remplacement) ;
pas de shaping réel (bitmap 5×7, accents repliés), de `text-align`,
de `position` ou de conformité html5lib. Un rayon uniforme CSS et la
compression PNG sont pris en charge.

### 4. Finitions de la barre maison

Le glyphe distingue agrandissement et restauration. `--native-frame` active la
barre système avec Snap Layouts. Le survol du bouton HTML dans la barre
maison reste à intégrer.

### 5. Installeur

Le packaging accepte un certificat Authenticode et vérifie les signatures.
L'installeur propose `--license` et retire uniquement ses propres fichiers.
L'assistant graphique existe et reprend le dossier déjà enregistré lors d'une
mise à jour. La signature de la publication, la mise à jour automatique,
l'installation par machine et le raccourci Bureau restent ouverts.

### 6. Dette de documentation et d'outillage

`kitten-search-rs` conserve son workspace séparé. La CI et le script de
distribution lancent ses tests. `docs/IMPROVEMENTS.md` sépare l'historique
livré du backlog.
Fichiers non suivis, laissés hors commits : `open-kitten.png`,
`tools/cdp.mjs`, `tools/list-windows.ps1`, `tools/ui-review.ps1`.

## Comment vérifier

```powershell
cargo test --workspace --manifest-path native/rust/Cargo.toml
cargo build --release --manifest-path native/rust/kitten-shell/Cargo.toml --bin open-kitten
.\native\rust\target\release\open-kitten.exe --self-test
.\native\rust\target\release\kitten-setup.exe --check
```

Une fenêtre ouverte est nécessaire pour `--ui-smoke-test`,
`--private-smoke-test` et pour juger l'interface ; ne pas les lancer sur une
machine sans bureau.

## Conventions

- Commits : sujet à l'impératif, corps qui explique le pourquoi, pied
  `🤖 Generated with Codebuff` / `Co-Authored-By: Codebuff <noreply@codebuff.com>`.
- Pas d'outil externe ajouté sans nécessité : l'installeur et le PNG sont
  écrits à la main justement pour ça.
- Toute modification d'interface se dit « non vue » tant qu'une fenêtre ne l'a
  pas confirmée ; une compilation ou un test de chaîne n'est pas un rendu.
- `cargo fmt --all` reformate aussi des fichiers hors sujet : vérifier le diff
  et annuler ce qui n'appartient pas au changement.
