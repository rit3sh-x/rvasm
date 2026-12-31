import { readStoredChoice, writeStored } from './persist';

export const THEME_CHOICES = ['system', 'light', 'dark'] as const;
export type ThemeChoice = (typeof THEME_CHOICES)[number];

class Theme {
    choice = $state<ThemeChoice>(readStoredChoice('theme', THEME_CHOICES, 'system'));

    constructor() {
        this.apply();
    }

    set(choice: ThemeChoice) {
        this.choice = choice;
        writeStored('theme', choice);
        this.apply();
    }

    private apply() {
        const root = document.documentElement;
        if (this.choice === 'system') {
            delete root.dataset['theme'];
        } else {
            root.dataset['theme'] = this.choice;
        }
    }
}

export const theme = new Theme();
