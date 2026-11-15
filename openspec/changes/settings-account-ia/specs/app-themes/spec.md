# Spec Delta — app-themes

## Purpose

An app-wide theme system that skins the whole application chrome — independent
from profile themes, which stay scoped to profile pages. One theme roster serves
both scopes through shared palettes.

## ADDED Requirements

### Requirement: App-wide theme roster
The app SHALL support these themes: Default, Terminal, XP, 1999 (redone as a
polished Y2K desktop aesthetic), Retrofuturistic (Y2K-futurism: glassy, chrome,
aqua), Light (clean modern), and Dark (a proper ergonomic dark mode — not an
inverted terminal). The user's chosen theme applies to the entire app chrome:
navigation, feed, cards, and controls.

#### Scenario: Selecting an app theme
- **WHEN** the user selects a theme in Settings → Appearance
- **THEN** the whole application chrome restyles live, without a reload

#### Scenario: Dark is a real dark mode
- **WHEN** the user selects Dark
- **THEN** surfaces use a dark palette designed for readability (background,
  text, borders, elevation distinct), not a color-inverted Terminal palette

#### Scenario: 1999 is the redone Y2K aesthetic
- **WHEN** the user selects 1999
- **THEN** the app renders the polished Y2K desktop aesthetic (replacing the
  old 1999 palette in place — same theme identity, new visual design)

### Requirement: Profile themes remain profile-scoped
Profile-page themes SHALL continue to apply only within profile pages (the
profile theme wrapper), independent of the app-wide theme. A visitor's app
chrome keeps the viewer's app theme while a profile shows the profile owner's
profile theme.

#### Scenario: Profile theme does not leak into the app
- **WHEN** a user with the Dark app theme views a profile with the XP profile
  theme
- **THEN** the profile page shows the XP theme and the surrounding app chrome
  stays Dark

### Requirement: Theme preference persistence and legacy values
The chosen app theme SHALL persist per account. Existing stored theme values
(`default`, `terminal`, `1999`, `xp`) SHALL remain valid and map to their
themes; the roster's new values are added. An unknown stored value SHALL fall
back to Default.

#### Scenario: Legacy value loads
- **WHEN** a user whose stored theme is `xp` loads the app
- **THEN** the app chrome renders the XP theme with no migration prompt

#### Scenario: Unknown value falls back
- **WHEN** a stored theme value is not in the roster
- **THEN** the app renders Default and the Settings selector shows Default
  selected

### Requirement: Theme selection surface
Settings → Appearance SHALL present the full roster as a selector with the
current theme indicated, and saving applies the selection as the account's
persistent app theme.

#### Scenario: Save theme
- **WHEN** the user picks Retrofuturistic and saves
- **THEN** Retrofuturistic becomes the account's app theme and applies to the
  chrome immediately
