# softlight

Logiciel de régie en Rust : lumière DMX, pixel mapping, vidéo projetée (plus tard laser et visualiseur 3D). Il tourne pendant de vrais shows : un plantage ou un noir sur scène est la pire panne. Écrire à l'utilisateur en français simple, sans jargon de code.

## Où trouver quoi

- `docs/reprise.md` : où on en est, ce qui attend. À lire en premier, à tenir à jour en fin de session.
- `docs/roadmap.md` : l'ordre du travail et les priorités. Fait foi.
- `docs/plan-vague3.md` : règles de code (sections 1.1 à 1.3) et détail des nouveautés à venir (section 4).
- `docs/cahier-des-charges.md` : ce que le logiciel doit faire. Fait foi ; section 8 = règles de code.
- `docs/carte-du-code.md` : fils d'exécution, flux d'une image, rôle de chaque fichier, « où regarder pour… » (section 5).
- `docs/softlight.md` : mode d'emploi. `docs/fiche-*.md` : décisions par fonction.
- `apps/softlight` : le programme. `crates/sl-*` : moteur, protocoles, boîtiers, fichiers ; ils ne dépendent jamais de l'interface.
- `spikes/` : anciens essais et maquette. Ne pas les modifier ni s'en servir comme référence.

## Façon de travailler

1. Nouvelle fonction : en parler d'abord, coder après l'accord de l'utilisateur. Lui demander ce qu'il veut voir et faire, pas des choix techniques internes.
2. Chercher l'existant avec Graphify et la carte du code avant d'écrire.
3. Faire le plus petit changement complet (Ponytail), avec ses tests.
4. Vérifier : `cargo test --workspace` et `cargo clippy --workspace --all-targets`, sans avertissement.
5. Mettre à jour `docs/` si le comportement, un fichier ou une décision change.
6. Un commit par étape vérifiée (`feat:`, `fix:`, `docs:`…). Jamais de push sans demande.

Ne jamais ouvrir une fenêtre softlight (`cargo run`, mesures, captures) sans un oui de l'utilisateur à ce moment-là : elle s'ouvre sur son écran. Le dire aussi aux sous-agents.

Agents en parallèle : un worktree et un `CARGO_TARGET_DIR` par agent, sinon les compilations se mélangent.

## Ponytail : écrire moins

Le plugin donne ses règles à chaque session. Là où elles s'opposent au projet, le projet gagne :

- Commentaires : garder l'en-tête `//!` de chaque module (rôle, qui l'appelle, sur quel fil) et les commentaires « pourquoi », même sur plusieurs lignes.
- Tests : moteur, protocoles et fichiers gardent leurs tests écrits avant le code (80 % visés), pas un seul petit test.
- Ne jamais simplifier sans demande : noir d'urgence, priorités des valeurs, confirmations avant une action risquée, limites des moteurs, lecture des anciens fichiers de show, copie de secours.
- « Déjà dans le projet » veut dire `apps/` et `crates/`, pas `spikes/`.

Raccourci assumé : `// shortcut: <limite>, <quand l'améliorer>`. `/ponytail-debt` les liste.

## Graphify : chercher avant de lire

Carte des liens du code, calculée sur la machine, sans IA, dans `graphify-out/` (hors git, une par worktree). La créer ou la rafraîchir (quelques secondes) au début d'une tâche de code et après des changements :

    graphify update .

| Question | Commande |
|---|---|
| Où est défini X ? | `graphify def X` |
| Qui appelle X ? (avant toute modification) | `graphify callers X --depth 2` |
| Qui utilise ce fichier ? | `graphify importers <fichier>` |
| Que contient ce fichier ? | `graphify outline <fichier>` |

Nom ambigu : `<fichier>:<nom>`. Limites constatées sur ce code :

- `callers` rate des appels `self.methode()` d'un fichier à l'autre ; lire aussi ses lignes « graph-miss ».
- `tests` et `chain` répondent parfois « rien » à tort : confirmer par une recherche de texte avant de conclure.
- `query` (question libre) est trop bruyant ici ; préférer la carte du code.

Si `graphify` manque : `uv tool install graphifyy==0.9.129` (deux « y »). Ne pas lancer `graphify install` : il ajoute des hooks à chaque lecture de fichier.
