<template>
  <svg viewBox="0 0 512 512" aria-hidden="true">
    <!-- A hextech hex: a gold rim lit from the top left, a fine inner line, a cream lens. -->
    <defs>
      <linearGradient id="rim" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" stop-color="#f0d590" />
        <stop offset="0.5" stop-color="#785a28" />
        <stop offset="1" stop-color="#c8aa6e" />
      </linearGradient>
      <linearGradient id="face" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="#1d2531" />
        <stop offset="1" stop-color="#0e131b" />
      </linearGradient>
    </defs>
    <polygon
      points="256,40 443,148 443,364 256,472 69,364 69,148"
      fill="url(#face)"
      stroke="url(#rim)"
      stroke-width="34"
    />
    <polygon
      points="256,92 398,174 398,338 256,420 114,338 114,174"
      fill="none"
      stroke="#785a28"
      stroke-width="8"
    />
    <circle cx="236" cy="236" r="78" fill="none" stroke="#f0e6d2" stroke-width="30" />
    <line
      x1="294"
      y1="294"
      x2="350"
      y2="350"
      stroke="#f0e6d2"
      stroke-width="36"
      stroke-linecap="round"
    />
  </svg>
</template>
