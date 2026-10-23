// Demo states for the browser mock, driven by the URL hash, so every screen can be opened
// directly for review and screenshots. Examples:
//   #view=catalog&cat=gaming&select=steam,discord
//   #view=install&install=chrome,vlc,steam,battlenet&theme=dark
import { catalog } from './stores/catalog.svelte';
import { settings } from './stores/settings.svelte';
import { ui, type View } from './stores/ui.svelte';
import { profiles } from './stores/profiles.svelte';
import { install } from './stores/actions';

export async function runDemo(hash: string) {
  const q = new URLSearchParams(hash.replace(/^#/, ''));
  const theme = q.get('theme');
  if (theme === 'dark' || theme === 'light') {
    settings.forcedTheme = theme;
    settings.apply();
  }
  const select = q.get('select');
  if (select) catalog.add(select.split(','));
  const cat = q.get('cat');
  const view = q.get('view') as View | null;
  if (view === 'catalog') ui.showCatalog(cat);
  else if (view === 'profile') ui.showProfile(q.get('profile') ?? profiles.list[0]?.id ?? '');
  else if (view) ui.view = view;
  if (q.get('search')) ui.search = q.get('search')!;
  const toInstall = q.get('install');
  if (toInstall) await install(toInstall.split(','));
  if (q.get('save')) ui.saveProfile = { id: null, name: '', apps: [...catalog.selected] };
}
