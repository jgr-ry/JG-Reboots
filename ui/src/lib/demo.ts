// Demo states for the browser mock, driven by the URL hash, so every screen can be opened
// directly for review and screenshots. Examples:
//   #view=catalog&cat=gaming&select=steam,discord
//   #view=install&install=chrome,vlc,steam,battlenet&theme=dark
//   #view=recipe&recipe=r1   #run=r1 (stops at the restart)   #setup=1   #whatsNew=1.0.0
//   #view=recipe&picker=apps   #update=1.1.0   #view=optimize&tab=startup
import { catalog } from './stores/catalog.svelte';
import { settings } from './stores/settings.svelte';
import { ui, type View } from './stores/ui.svelte';
import { profiles } from './stores/profiles.svelte';
import { install, runRecipe } from './stores/actions';
import { updates } from './stores/updates.svelte';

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
  else if (view === 'recipe') ui.showRecipe(q.get('recipe') ?? 'r1');
  else if (view) ui.view = view;
  const tab = q.get('tab');
  if (tab === 'maintenance' || tab === 'startup' || tab === 'power') ui.optimizeTab = tab;
  if (q.get('search')) ui.search = q.get('search')!;
  const toInstall = q.get('install');
  if (toInstall) await install(toInstall.split(','));
  if (q.get('save')) ui.saveProfile = { id: null, name: '', apps: [...catalog.selected] };
  const run = q.get('run');
  if (run) await runRecipe(run);
  if (q.get('setup')) ui.setup = true;
  if (q.get('whatsNew')) ui.whatsNew = q.get('whatsNew');
  const picker = q.get('picker');
  if (picker === 'apps' || picker === 'tweak' || picker === 'appx' || picker === 'script' || picker === 'maintenance') ui.picker = { kind: picker, onpick: () => {} };
  if (q.get('update')) updates.available = { version: q.get('update')!, notes: null, date: null };
}
