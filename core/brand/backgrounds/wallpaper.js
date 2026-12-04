const wallpaper = document.createElement('div');
const video = document.createElement('video');
wallpaper.className = 'aveu-wallpaper';
wallpaper.setAttribute('aria-hidden', 'true');
video.muted = true;
video.loop = true;
video.playsInline = true;
video.preload = 'none';
video.tabIndex = -1;
video.poster = new URL('./website-wallpaper.webp', import.meta.url).href;
wallpaper.append(video);
document.body.classList.add('has-aveu-wallpaper');
document.body.prepend(wallpaper);

const motion = matchMedia('(prefers-reduced-motion: reduce)');
const pause = document.querySelector('[data-wallpaper-pause]');
const monochrome = document.querySelector('[data-wallpaper-monochrome]');
const source = new URL('./website-wallpaper.mp4', import.meta.url);

function updateMotion() {
  if (pause) pause.hidden = motion.matches;
  if (motion.matches || document.hidden || pause?.getAttribute('aria-pressed') === 'true') {
    video.pause();
    return;
  }
  if (!video.hasAttribute('src')) video.src = source.href;
  video.play().catch(() => {});
}

pause?.addEventListener('click', () => {
  const paused = pause.getAttribute('aria-pressed') !== 'true';
  pause.setAttribute('aria-pressed', String(paused));
  updateMotion();
});
monochrome?.addEventListener('click', () => {
  const enabled = wallpaper.toggleAttribute('data-monochrome');
  monochrome.setAttribute('aria-pressed', String(enabled));
});
document.addEventListener('visibilitychange', updateMotion);
motion.addEventListener('change', updateMotion);
updateMotion();
