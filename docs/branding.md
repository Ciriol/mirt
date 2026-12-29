# Identité visuelle mirt-core

> 🇫🇷 **Français** · 🇬🇧 [English](en/branding.md)

![Planche de l’identité visuelle mirt-core](assets/branding/mirt-brand-board.svg)

## Idée directrice

L’identité « Canopée » associe la précision d’une bibliothèque Rust à une
structure vivante qui grandit. Le symbole représente deux racines indépendantes
qui partagent un descendant puis se ramifient : cette fusion ne forme pas de
diamant, car les racines ne sont pas comparables. C’est une représentation
directe du multitree.

**Miri**, une petite renarde gardienne des multitrees, rend la marque plus
chaleureuse. Sa queue dessine un graphe récursif et le symbole de son plastron
rappelle le logo. Elle est curieuse, précise et fiable — jamais décorative au
point de masquer l’information.

## Fichiers livrés

| Asset | Fichier | Usage |
|---|---|---|
| Logo principal | [`mirt-logo.svg`](assets/branding/mirt-logo.svg) | README, documentation et supports clairs |
| Logo inversé | [`mirt-logo-reverse.svg`](assets/branding/mirt-logo-reverse.svg) | Fonds bleu Nuit ou photographies sombres |
| Symbole seul | [`mirt-mark.svg`](assets/branding/mirt-mark.svg) | Favicon, avatar, petite interface |
| Mascotte | [`miri-mascot.svg`](assets/branding/miri-mascot.svg) | Guides, tutoriels et communications communauté |
| Planche vectorielle | [`mirt-brand-board.svg`](assets/branding/mirt-brand-board.svg) | Présentation modifiable de l’identité |
| Carte sociale PNG | [`mirt-social-card.png`](assets/branding/mirt-social-card.png) | Prévisualisation GitHub, 1280 × 640 px |
| Tokens CSS | [`mirt-palette.css`](assets/branding/mirt-palette.css) | Réutilisation des couleurs dans les interfaces |

Tous les SVG sont autonomes : aucun script, aucune image liée et aucune police
externe. Le lettrage du logo et les textes de la planche sont vectorisés.

## Palette

| Nom | Hex | Token CSS | Rôle |
|---|---|---|---|
| Bleu Nuit | `#16324F` | `--mirt-night` | Texte principal, contours, fonds sombres |
| Vert Canopée | `#0F766E` | `--mirt-canopy` | Couleur primaire, liens et actions |
| Menthe | `#DDF4EC` | `--mirt-mint` | Surfaces douces et mise en évidence |
| Ambre Sève | `#F2B134` | `--mirt-sap` | Accent, racines et attentions positives |
| Corail | `#C24838` | `--mirt-coral` | Alerte ou accent secondaire |
| Blanc Nuage | `#F7FAF9` | `--mirt-cloud` | Fond principal et texte sur fond sombre |
| Ardoise | `#52677A` | `--mirt-slate` | Texte secondaire et légendes |

Après inclusion de `mirt-palette.css` :

```css
.card {
  color: var(--mirt-night);
  background: var(--mirt-cloud);
  border-color: var(--mirt-mint);
}

.card a {
  color: var(--mirt-canopy);
}
```

### Contraste et accessibilité

| Texte / fond | Ratio | Niveau WCAG |
|---|---:|---|
| Nuit / Nuage | 12,47:1 | AAA |
| Nuage / Nuit | 12,47:1 | AAA |
| Nuit / Menthe | 11,37:1 | AAA |
| Canopée / Nuage | 5,21:1 | AA |
| Nuage / Canopée | 5,21:1 | AA |
| Nuit / Sève | 6,93:1 | AA |
| Corail / Nuage | 4,67:1 | AA |
| Ardoise / Nuage | 5,59:1 | AA |

Ces couples conviennent au texte courant. Ne pas utiliser Sève, Menthe ou Nuage
pour du texte courant sur un fond Nuage. Ne jamais communiquer une erreur par la
seule couleur : ajouter toujours une icône ou un libellé.

## Logo

- Conserver une zone libre autour du logo égale au diamètre d’un nœud racine.
- Largeurs minimales : 140 px pour le logo complet, 24 px pour le symbole.
- Utiliser `mirt-logo-reverse.svg` sur Nuit ; ne pas inverser les couleurs soi-même.
- Ne pas déformer, tourner, reconfigurer, ajouter d’ombre ou changer les couleurs.
- Pour un très petit favicon, utiliser uniquement `mirt-mark.svg`.

## Miri

- Réserver Miri aux guides, exemples, notes de version et espaces communauté.
- Largeur minimale recommandée : 96 px ; conserver le SVG transparent.
- Ne pas la placer dans les messages d’erreur, les benchmarks ou les schémas techniques.
- Ne pas modifier son expression, sa queue ou les couleurs de son plastron.

## Typographie

Utiliser **Inter** pour les supports éditoriaux, avec `system-ui` et sans-serif
comme replis. Réserver une monospace au code. Les SVG livrés ne nécessitent
aucune installation de police.

## Prévisualisation GitHub

Dans **Settings → General → Social preview**, téléverser
[`mirt-social-card.png`](assets/branding/mirt-social-card.png). Le PNG est
exporté en 1280 × 640 px depuis la planche vectorielle.

## Licence

Les illustrations et le lettrage original sont fournis sous la licence MIT du
projet. La planche utilise des contours de la police Inter (SIL OFL) ; aucun
fichier de police n’est redistribué.
