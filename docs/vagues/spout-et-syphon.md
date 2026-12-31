# Suite du lot 5 : Spout et Syphon, à côté de NDI

31 décembre 2026, branche `suite/spout-et-syphon`, partie de `suite/voir-en-3d`. Écrit pour être relu. Demandé par l'utilisateur : les trois, au choix. **Spout essayé sur un vrai Windows 11** (machine virtuelle, sans vraie carte graphique). **Syphon essayé sur un Mac de GitHub** (virtuel) : l'image est juste, la vitesse trop basse et pas encore expliquée.

| | Où | Entre |
|---|---|---|
| **NDI** | Windows, Mac, Linux | plusieurs ordinateurs, ou un seul |
| **Spout** | Windows | deux logiciels du même ordinateur |
| **Syphon** | Mac | deux logiciels du même ordinateur |

## Ce qui est fait et branché

- **Envoyer** : l'inspecteur d'une sortie, « Envoyer aussi à d'autres logiciels ». Une case par façon, toutes en même temps si on veut. Une façon impossible sur cet ordinateur est grisée, avec la raison.
- **Recevoir** : « Ajouter une caméra », une partie par façon.
- **Rien à installer** pour Spout et Syphon : Spout est écrit dans softlight, Syphon est livré dans l'app Mac. NDI reste à installer.
- **Noir d'urgence** et image noire en dernier, comme NDI.

## Choix faits sans l'utilisateur, à valider

- Spout est réécrit en Rust, d'après son code public, plutôt que livré sous forme de bibliothèque : rien à ajouter au programme.
- L'image passe par la mémoire de l'ordinateur, pas de carte à carte (`// shortcut:`). Mesuré : 60 images par seconde en Full HD, même sans carte graphique.
- Spout ne dit pas si un logiciel lit : l'image est donc toujours fabriquée quand la case est cochée.
- Un show garde le nom de la source, comme pour NDI.

## À relire en premier

- `crates/sl-share/src/spout/card.rs`, `spout/named.rs`, `syphon/raw.rs`, `ndi.rs` : les seuls fichiers avec du code `unsafe`. Chaque endroit dit pourquoi il est sûr.
- `broadcast.rs` : le noir et la fin, communs aux trois.

`sl-ndi` s'appelle maintenant `sl-share`, et `ndi_output.rs` `shared_output.rs`.

## Vérifié, vu, à essayer

- **Spout, softlight vers softlight, Windows 11** : 59,8 images par seconde en Full HD, couleurs exactes, bon sens, noir reçu en 10 ms.
- **Avec les programmes d'exemple de Spout** : dans les deux sens, image juste.
- **softlight entier sur Windows 11** : le show démo s'ouvre, une sortie part en Spout et un autre programme la lit (bonne image, noir au bouton « Noir ») ; une source Spout s'ajoute et se joue (« En direct · 1920 × 1080 »).
- **Installateur Windows** essayé sur ce même Windows : copie, raccourcis, lancement, vue 3D avec une scène.
- **Un défaut trouvé et corrigé ainsi** : le noir de fin n'arrivait pas. L'image était annoncée avant d'être écrite.
- **NDI** : son essai est maintenant `cargo run --release -p sl-share --example share_trial -- ndi both`.
- **Attend du matériel** : une vraie carte graphique, deux cartes dans un même PC, Resolume, MadMapper, OBS.
- **Syphon, softlight vers softlight, sur un Mac de GitHub** (virtuel) : couleurs exactes, bon sens, noir d'urgence reçu en 20 ms, noir de fin reçu, source retirée de la liste. **Vitesse : 19 images par seconde en Full HD sur 60 envoyées.** Cause inconnue : Mac virtuel ou vrai défaut. Ce n'est pas la boucle principale de l'essai : Syphon n'y passe que pour la liste des sources.
- **Pour le savoir**, l'essai affiche maintenant la durée de chaque étape de Syphon sans aucune pause, et la durée réelle d'une pause de 2 ms. Étapes courtes et pauses longues : c'est la machine. Étapes longues : c'est Syphon ou softlight.
- `mac.yml` fait cet aller et retour à la main ou pour une version. Une image fausse, un noir qui manque ou moins de 5 images par seconde : pas de version Mac. Entre 5 et 50 : un avertissement seulement sur GitHub, une erreur sur un vrai Mac.
- **À essayer sur un vrai Mac** : la vitesse, et le sens de l'image (haut et bas) avec un autre logiciel.
