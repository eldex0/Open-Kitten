# CODEX — état d'Open Kitten

Mis à jour le 2026-12-30, après la préparation de la version Windows 1.1.0
(fonctions Brave) et de l’application Android 1.0.0. Ce fichier dit ce qui est fait, ce
qui reste et comment vérifier. Il ne remplace ni `README.md` (usage) ni
`docs/` (contrats).

## En un regard

La version Windows 1.1.0 est disponible en ZIP portable et en installateur.
Validation locale sur Windows x64 : 205 tests Rust, 9 tests de recherche, 18
contrôles intégrés. Le cycle d'installation, de réinstallation et de
désinstallation a été testé par l'agent précédent, pas relancé ici.

| Question | Réponse courte | Détail |
|---|---|---|
| Le navigateur est-il en Rust ? | Oui, `native/rust/` (≈16 000 lignes) | seul shell maintenu ; le C++/Qt et CMake sont supprimés |
| A-t-il son propre moteur ? | Oui, `kitten-engine`, utilisé pour la lecture isolée, la politique d'URL et l'aperçu Win32 | les onglets interactifs passent par WebView2, voir reste 1 |
| A-t-il son propre installeur ? | Oui, `kitten-setup`, sans outil externe | non signé par défaut, voir reste 4 |
| La barre de titre Windows est-elle là ? | Le navigateur dessine la sienne | `--native-frame` rend la barre Windows, voir reste 3 |
| Quelle palette ? | celle de kittencode.net | `#0b0c1a`, `#9164ed`, `#c6b0ff`, `#ffb567`, `#a4ffdc` |

## Ce qui est fait

### Le shell (`kitten-shell`)

- Fenêtre Win32 + WebView2, onglets (épingler, glisser-réordonner, menu
  contextuel), barre d'adresse avec complétions, favoris, historique,
  téléchargements persistés (`downloads.json`), fenêtres privées, session
  restaurée, recherche dans la page, zoom, raccourcis clavier, menus natifs.
- Bouclier modèle Brave, par site : liste de filtres embarquée (syntaxe
  Adblock Plus : hôtes, exceptions, `$third-party`, `$domain=`, types de
  ressource) dans `security_core/src/filters.rs` et `shields_list.txt` ;
  masquage d’éléments (`##sélecteur`) injecté dans la page ; le bouton bouclier
  coupe ou rallume le bouclier pour le site affiché (`shields.json`) ; le menu
  bloque les scripts pour le site courant ; compteur par onglet ; paramètres
  `utm_*` retirés, redirections HTTPS→HTTP refusées.
- HTTPS-Only (modèle Brave, actif par défaut) : les navigations HTTP sont
  mises à niveau en HTTPS (adresse tapée, clic de lien, redirection non
  concernée) ; si le chargement HTTPS échoue, une page d’avertissement propose
  de continuer en HTTP pour cet hôte pendant la session ; réglage
  `kitten://toggle/https`.
- Interface modèle Brave : groupes d’onglets à cinq couleurs (menu contextuel
  d’onglet, pastille de groupe repliable, conservés dans la session),
  onglets verticaux (réglage `kitten://toggle/vertical`, le chrome devient une
  barre latérale gauche de 232 px), mise en veille des onglets (au plus 8
  rendus vivants ; les onglets inactifs non épinglés libèrent leur rendu et
  rechargent à la sélection, aussi via le menu contextuel).
- Pause/reprise des téléchargements : `kitten://downloads` affiche Pause pour
  un téléchargement en cours et Reprendre pour un téléchargement en pause ou
  interrompu (si `can_resume`), via les routes
  `kitten://downloads/pause/<n>` et `kitten://downloads/resume/<n>` ; l’état
  « En pause » vient de `DownloadInterruptReason::UserPaused`.
- Lecture isolée (`Ctrl+E`) : `kitten-engine` analyse le document, le nettoie et
  `reader_html` ne ré-émet que du balisage sûr.
- Barre de titre maison : `WS_CAPTION` retiré, `WS_THICKFRAME` gardé
  (redimensionnement, aimantage, ombre), boutons réduire/agrandir/fermer dans
  la barre d'onglets, déplacement par la bande d'onglets. `--native-frame` ou
  `OPEN_KITTEN_NATIVE_FRAME=1` rend la barre système.
- Palette et style de `kittencode.net` appliqués à la barre et à toutes les
  pages internes : fond dégradé violet/turquoise, surbrillance en verre,
  pastilles, titres en dégradé, Geist avec repli système.
- Aperçu Win32 autonome : `--engine` ouvre la page d'accueil interne peinte par
  `kitten_engine::render_document` et `StretchDIBits`, sans WebView2 ;
  `--engine-render=<png>` exporte l'image.

### Le moteur (`kitten-engine`)

- `html.rs` : analyseur tolérant, arbre pré-ordre, limite 50 000 nœuds / 256 de
  profondeur.
- `css.rs` : sélecteurs (type, `.classe`, `#id`, descendants), `border`,
  valeurs multiples, unités `px/%/em/rem/vw/vh`, at-rules sautées, rayon
  uniforme.
- `layout.rs` : boîtes bloc et inline, marges fusionnées une fois, `padding`
  droit, largeur des images, limite de largeur.
- `font.rs` : bitmap 5×7, accents repliés sur la lettre de base.
- `paint.rs` : `Canvas` RGBA, couleurs CSS, fond, bordures, texte, lignes ;
  PNG compressé avec `miniz_oxide`.
- `url_policy.rs` : `is_safe_web_url`, partagé avec le shell.
- `presenter.rs` (dans le shell) : `Canvas` → DIB haut→bas / bas→haut.

### L'installeur (`kitten-setup`)

- Rust pur, charge utile embarquée (2,5 Mio : navigateur +
  `WebView2Loader.dll`), 3,0 Mo au total.
- Assistant PowerShell/WinForms : choix du dossier, lancement après
  installation, réutilisation du dossier enregistré lors d'une mise à jour.
- Installe dans `%LOCALAPPDATA%\Programs\OpenKitten`, raccourci Menu Démarrer,
  entrée HKCU de désinstallation, conserve le profil et les fichiers étrangers.
- `--check` imprime le plan sans rien écrire, `--silent` se passe de
  l'assistant, `--license` affiche la licence, `--uninstall` retire les fichiers
  installés, `--dir <chemin>` change la cible.
- `packaging/build-rust.ps1` produit `release/OpenKitten-1.1.0-portable.zip`,
  `release/OpenKitten-1.1.0-setup.exe` et `SHA256SUMS.txt` ; accepte un
  certificat Authenticode (`-SigningThumbprint`, `-TimestampUrl`).

### Corrections

Sept bugs corrigés : parent peint sur ses enfants, double marge, lignes vides,
texte sur bordure, puces débordantes, `@media` qui fuyait dans la cascade,
allocation `Canvas` non bornée.

### Vérifications

| Commande | Résultat |
|---|---|
| `cargo test --workspace` | 205 tests, 0 échec |
| `cargo test --manifest-path kitten-search-rs/Cargo.toml` | 9 tests, 0 échec |
| `cargo build --release --manifest-path native/rust/kitten-shell/Cargo.toml --bin open-kitten` | OK, `open-kitten.exe` 2,6 Mo |
| `open-kitten.exe --self-test` | `18 of 18 checks passed`, exit 0, WebView2 159.0.4402.78 |
| `cargo clippy --workspace --all-targets` | 34 avertissements, non bloquants |
| `kitten-setup.exe --check` | `embedded payload, 2 file(s), 2.7 MiB`, rien écrit |
| `cargo audit` (`native/rust` et `kitten-search-rs`) | 0 vulnérabilité, 0 avertissement |

Non vérifié ici : l'interface à l'écran (pas de fenêtre observable), les
smoke tests `--ui-smoke-test` / `--private-smoke-test`, et l'installation
réelle.

## Ce qui reste

Le modèle Brave demandé est en place (bouclier par site, HTTPS-Only, groupes
et onglets verticaux, veille des onglets, pause/reprise). Suite possible :
téléchargement/mise à jour de listes de filtres, noms de groupes personnalisés,
anti-empreinte numérique, signature des publications.

### 1. Brancher le moteur dans les onglets — le vrai travail

`--engine` est un aperçu statique, sans interaction. Le navigateur interactif
continue d'utiliser WebView2. Chemin proposé, du plus sûr au plus risqué :

1. Comparer l'aperçu `--engine` avec la page WebView2.
2. Intégrer le rendu du moteur à un onglet de diagnostic.
3. Étendre page par page après validation de la parité.

### 2. Limites connues du moteur

Pas de flexbox ni de grid ; pas de décodeur d'image (boîte de remplacement) ;
pas de shaping réel (bitmap 5×7, accents repliés) ; pas de `text-align`,
de `position` ni de conformité html5lib. Un rayon uniforme CSS et la
compression PNG sont pris en charge.

### 3. Bouclier : suite du modèle Brave

Liste de filtres fixe et embarquée : pas de téléchargement ni de mise à jour de
listes (EasyList, uBlock), pas de règles procédurales `#?#` ni d’expressions
régulières (ignorées, jamais élargies). Le blocage de scripts par site n’a pas
encore de panneau dédié (entrée de menu seulement). Pas d’anti-empreinte
numérique.

### 4. Android

Le dossier `android/` (Kotlin/Gradle, 14 fichiers `.kt`) est suivi sur la
branche `android-1.0.0`. Version 1.0.0 : interface mobile alignée sur Safari (page plein écran,
barre flottante en bas avec pilule d’adresse, page d’accueil « Favoris »,
onglets en cartes), modèle Brave repris du PC (liste de filtres embarquée
`assets/shields_list.txt`, masquage d’éléments, scripts et bouclier par site,
HTTPS-Only avec repli HTTP pour la session, groupes d’onglets, veille des
onglets au-delà de quatre moteurs vivants), et trois fonctions de page :
recherche dans la page, version pour ordinateur par site (agent Chrome bureau,
réglage `siteDesktop`) et zoom de texte par site de 50 à 200 % (`siteZoom`).
Un panneau Paramètres dans le menu rassemble HTTPS-Only, le choix du moteur
de recherche (DuckDuckGo par défaut, Google, Bing, Ecosia), les boucliers,
l’effacement des cookies, données de site, cache et historique, les réglages
des onglets et les versions de l’application et d’Android WebView.
Pas de pause/reprise des téléchargements : le DownloadManager d’Android ne
propose ni pause ni reprise. Pas de barre latérale verticale sur téléphone.
L'application utilise le WebView Android, DuckDuckGo au lieu de Kitten Search
local, et n'a pas de CI. L'APK de version 1.0.0 est signé avec une clé locale
(`android/keystore/` et `android/keystore.properties`, ignorés par git) ; les
keystores et mots de passe ne sont pas publiés.

### 5. Finitions de la barre maison

Le glyphe distingue agrandissement et restauration. Le survol du bouton réduit
ou agrandi pour ouvrir les Snap Layouts de Windows 11 reste à intégrer ; d'ici
là, `--native-frame` les fournit.

### 6. Installeur

La signature de la publication, la mise à jour automatique, l'installation par
machine (HKLM) et le raccourci Bureau restent ouverts. L'assistant repose sur
PowerShell et WinForms.

### 7. Dette de documentation et d'outillage

`kitten-search-rs` garde son workspace séparé (testé par la CI et le script de
distribution). `docs/IMPROVEMENTS.md` liste 131 changements livrés et un
backlog séparé. `main.rs` (≈3 600 lignes) reste à découper. 34 avertissements
Clippy à traiter avant de rendre le lint bloquant. `release/` garde les
artefacts 1.1.0 (Windows) et 1.0.0 (Android).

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
