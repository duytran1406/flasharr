<script lang="ts" module>
  import {
    AudioLines,
    Ban,
    CalendarDays,
    CircleHelp,
    Clock,
    CloudDownload,
    Compass,
    Download,
    Film,
    FolderHeart,
    FolderOpen,
    Globe,
    History,
    KeyRound,
    LayoutDashboard,
    LibraryBig,
    ListChecks,
    ListVideo,
    Search,
    Settings,
    SlidersHorizontal,
    Terminal,
    Tv,
    Waypoints,
  } from 'lucide-svelte';

  // Route data still uses Material ligature names. Import only the shell's Lucide glyphs.
  const icons: Record<string, typeof Search> = {
    dashboard: LayoutDashboard,
    movie_filter: Compass,
    explore: Compass,
    search: Search,
    manage_search: Search,
    video_library: LibraryBig,
    tune: SlidersHorizontal,
    calendar_month: CalendarDays,
    cloud_download: CloudDownload,
    download: Download,
    settings_suggest: Settings,
    playlist_add_check: ListChecks,
    queue: ListVideo,
    downloading: ListVideo,
    history: History,
    block: Ban,
    schedule: Clock,
    key: KeyRound,
    travel_explore: Globe,
    hub: Waypoints,
    terminal: Terminal,
    movie: Film,
    tv: Tv,
    live_tv: Tv,
    folder_open: FolderOpen,
    collections_bookmark: FolderHeart,
    dubbing: AudioLines,
  };
</script>

<script lang="ts">
  let { name, size = 20 }: { name: string; size?: number } = $props();
  const Icon = $derived(Object.hasOwn(icons, name) ? icons[name] : CircleHelp);
</script>

<Icon {size} strokeWidth={1.8} aria-hidden="true" />
