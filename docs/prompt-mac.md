# Prompt pour Claude Code sur le Mac

À coller dans Claude Code, ouvert dans le Terminal du Mac. Écrit le 20 décembre 2026 : l'app `softlight.app` fabriquée sur GitHub (`.github/workflows/mac.yml`, `packaging/macos/fabriquer-app.sh`) ne se lance pas sur le Mac de François.

Avant : installer Claude Code sur le Mac et s'y connecter. Le reste, la session s'en charge.

```text
Tu es sur le Mac de François (Mac à puce Apple). Projet softlight : logiciel de régie lumière en Rust,
dépôt GitHub PRIVÉ mrfrenchbox-debug/softlight. Écris-moi en français simple, sans jargon.

Problème : la version Mac fabriquée sur GitHub (softlight.app, dans softlight-mac.zip) ne se lance pas ici.
But : trouver pourquoi, corriger, et que softlight.app s'ouvre sur ce Mac. Rien d'autre (pas de nouvelle fonction).

1. Préparer (demande-moi avant chaque installation) :
   - outils Apple : xcode-select -p, sinon xcode-select --install ;
   - Homebrew (brew.sh) puis : brew install gh git ;
   - gh auth login (compte mrfrenchbox-debug ; je valide dans le navigateur) ;
   - Rust avec rustup (pas brew) : curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   - gh repo clone mrfrenchbox-debug/softlight ~/softlight && cd ~/softlight
   Puis lis CLAUDE.md, docs/reprise.md, et docs/verification-mac.md (sections 1 et 2).

2. Diagnostiquer l'app déjà téléchargée (cherche softlight.app dans ~/Downloads et /Applications) :
   - uname -m ; sw_vers ; xattr -l sur l'app ; codesign --verify --deep --strict --verbose=2 sur l'app ;
     spctl --assess --type execute --verbose sur l'app ;
   - lance le programme directement dans le Terminal et lis ce qu'il écrit :
     <chemin>/softlight.app/Contents/MacOS/softlight
     (dis-moi avant : une fenêtre s'ouvre sur mon écran) ;
   - les rapports de plantage : ls -t ~/Library/Logs/DiagnosticReports | head, et lis le dernier qui parle de softlight ;
   - log show --last 10m --predicate 'process == "softlight" OR eventMessage CONTAINS "softlight"' | tail -100
   Explique-moi la cause en deux ou trois phrases.

3. Comparer avec une compilation faite ici :
   cargo build --release -p softlight -p sl-test, puis lance target/release/softlight (dis-moi avant).
   Si elle marche et pas l'app : le problème est dans l'emballage (packaging/macos/fabriquer-app.sh,
   Info.plist, signature, dossiers demo/materiaux, src/data_paths.rs). Sinon : dans le code (premier lancement Mac).
   Fabrique l'app ici avec : packaging/macos/fabriquer-app.sh target/release dist, et essaie dist/softlight.app.

4. Corriger :
   - travaille sur une branche : git switch -c mac/lancement
   - le plus petit changement qui corrige, avec un test si c'est dans le code ;
   - cargo test --workspace et cargo clippy --workspace --all-targets doivent passer sans avertissement ;
   - règles du projet : CLAUDE.md et docs/plan-vague3.md section 1 (noir d'urgence, anciens shows, pas de unwrap…) ;
   - un commit par correction (fix: …), puis git push -u origin mac/lancement. Ne touche pas à main.

5. Vérifier en vrai : l'app corrigée s'ouvre, puis suis docs/verification-mac.md section 2
   (fenêtre dans l'écran, questions de macOS : réseau local, surveillance de l'entrée, micro).
   Note ce qui ne marche pas dans docs/vagues/mac-lancement.md (cause, correction, essais faits, ce qui reste),
   commit et push sur la même branche.

6. Dernier message : la cause, ce que tu as corrigé, le nom de la branche poussée, et ce qui reste à vérifier.
   Claude (sur le PC Linux) relira la branche et la fusionnera.
```
