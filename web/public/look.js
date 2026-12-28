try {
  const saved = JSON.parse(localStorage.getItem('short.device') ?? '{}').state?.look;
  const look = saved ?? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light');
  document.documentElement.setAttribute('data-mantine-color-scheme', look);
} catch {
  // Storage can be turned off; the app then picks the look itself.
}
