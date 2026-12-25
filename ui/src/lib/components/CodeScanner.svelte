<script lang="ts">
  import { onMount } from 'svelte';

  interface Props {
    onCode: (text: string) => boolean;
  }

  let { onCode }: Props = $props();
  const SCAN_EVERY_MS = 120;
  const SIDE = 720;
  const NOT_ALLOWED = 'Folio isn’t allowed to use the camera. Allow it in this device’s settings, or paste the link instead.';
  const NO_CAMERA = 'Folio couldn’t start the camera. Close other apps that use it and try again, or paste the link instead.';

  let video = $state<HTMLVideoElement>()!;
  let problem = $state<string | null>(null);
  let stranger = $state(false);
  let ready = $state(false);

  onMount(() => {
    let stream: MediaStream | null = null;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let run = 0;

    const stop = () => {
      run++;
      clearTimeout(timer);
      for (const track of stream?.getTracks() ?? []) track.stop();
      stream = null;
    };

    const start = async () => {
      stop();
      const mine = run;
      problem = null;
      try {
        const [opened, { decodeQR }] = await Promise.all([
          navigator.mediaDevices.getUserMedia({
            video: { facingMode: 'environment', width: { ideal: 1280 }, height: { ideal: 720 } },
            audio: false,
          }),
          import('qr/decode.js'),
        ]);
        if (mine !== run) {
          for (const track of opened.getTracks()) track.stop();
          return;
        }
        stream = opened;
        video.srcObject = opened;
        await video.play();
        ready = true;
        const canvas = document.createElement('canvas');
        const paint = canvas.getContext('2d', { willReadFrequently: true })!;
        const look = () => {
          if (mine !== run) return;
          const side = Math.min(video.videoWidth, video.videoHeight);
          if (side) {
            canvas.width = canvas.height = Math.min(side, SIDE);
            paint.drawImage(video, (video.videoWidth - side) / 2, (video.videoHeight - side) / 2, side, side, 0, 0, canvas.width, canvas.height);
            const found = read(() => decodeQR(paint.getImageData(0, 0, canvas.width, canvas.height)));
            if (found && onCode(found)) return stop();
            if (found) stranger = true;
          }
          timer = setTimeout(look, SCAN_EVERY_MS);
        };
        look();
      } catch (e) {
        if (mine === run) problem = (e as DOMException)?.name === 'NotAllowedError' ? NOT_ALLOWED : NO_CAMERA;
      }
    };

    const onVisibility = () => (document.hidden ? stop() : void start());
    document.addEventListener('visibilitychange', onVisibility);
    void start();
    return () => {
      document.removeEventListener('visibilitychange', onVisibility);
      stop();
    };
  });

  function read(decode: () => string): string | null {
    try {
      return decode();
    } catch {
      return null;
    }
  }
</script>

{#if problem}
  <p class="error" role="alert">{problem}</p>
{:else}
  <div class="view" class:ready>
    <video bind:this={video} muted playsinline aria-label="What the camera sees"></video>
    <span class="corners" aria-hidden="true"></span>
  </div>
  <p role="status">
    {#if stranger}That code isn’t from Folio. Use the one that <b>Add a device</b> shows.{:else}Point the camera at the code on your other device.{/if}
  </p>
{/if}

<style>
  .view {
    position: relative;
    align-self: center;
    width: min(100%, 320px, 46vh);
    aspect-ratio: 1;
    overflow: hidden;
    border-radius: var(--radius-lg);
    background: #000;
  }

  video {
    width: 100%;
    height: 100%;
    opacity: 0;
    object-fit: cover;
    transition: opacity var(--dur) var(--ease-out);
  }

  .ready video {
    opacity: 1;
  }

  .corners {
    --arm: 26px;
    --line-width: 3px;
    position: absolute;
    inset: 14%;
    background:
      linear-gradient(#fff 0 0) 0 0 / var(--arm) var(--line-width),
      linear-gradient(#fff 0 0) 0 0 / var(--line-width) var(--arm),
      linear-gradient(#fff 0 0) 100% 0 / var(--arm) var(--line-width),
      linear-gradient(#fff 0 0) 100% 0 / var(--line-width) var(--arm),
      linear-gradient(#fff 0 0) 0 100% / var(--arm) var(--line-width),
      linear-gradient(#fff 0 0) 0 100% / var(--line-width) var(--arm),
      linear-gradient(#fff 0 0) 100% 100% / var(--arm) var(--line-width),
      linear-gradient(#fff 0 0) 100% 100% / var(--line-width) var(--arm);
    background-repeat: no-repeat;
  }
</style>
