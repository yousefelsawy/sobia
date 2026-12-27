export interface ProfileDefinition {
  id: string;
  name: string;
  tagline: string;
  description: string;
}

export const BUILTIN_PROFILE_DEFINITIONS: readonly ProfileDefinition[] = [
  {
    id: "ps5_pro",
    name: "PS5 Pro",
    tagline: "Balanced ray tracing · 2× frame generation",
    description:
      "LMB’s console-style balanced starting point with ray reconstruction and frame generation enabled.",
  },
  {
    id: "series_x",
    name: "Xbox Series X",
    tagline: "Quality-first · 2× frame generation",
    description:
      "Favours higher image and lighting quality, with ray reconstruction off and frame generation available.",
  },
  {
    id: "series_s",
    name: "Xbox Series S",
    tagline: "Balanced · 2× frame generation",
    description:
      "A lighter balanced profile for smaller GPUs, with the more expensive ray features disabled.",
  },
  {
    id: "low_spec_8gb",
    name: "Low-Spec 8 GB",
    tagline: "Memory-conscious · 8 GB GPU target",
    description:
      "Keeps low-memory mode on and caps VRAM use for smaller graphics cards and 8 GB framebuffers.",
  },
  {
    id: "high_end_pc",
    name: "High-End PC",
    tagline: "Ultra detail · ray reconstruction · 2× FG",
    description:
      "Unlocks LMB’s highest detail and lighting tiers for a fast discrete GPU and a capable CPU.",
  },
];
