import {
  ActionIcon,
  Button,
  Card,
  Checkbox,
  createTheme,
  type CSSVariablesResolver,
  Drawer,
  Input,
  Modal,
  NumberInput,
  PasswordInput,
  SegmentedControl,
  Select,
  Switch,
  Table,
  Textarea,
  TextInput,
  Title,
} from '@mantine/core';

const field = { size: 'md' as const, errorProps: { role: 'alert' } };

export const theme = createTheme({
  primaryColor: 'rust',
  primaryShade: { light: 7, dark: 4 },
  colors: {
    rust: [
      '#FFF7ED',
      '#FFEDD5',
      '#FED7AA',
      '#FDBA74',
      '#FB923C',
      '#F97316',
      '#EA580C',
      '#C2410C',
      '#9A3412',
      '#7C2D12',
    ],
  },
  fontFamily: 'Inter, system-ui, sans-serif',
  fontFamilyMonospace: '"JetBrains Mono", monospace',
  headings: { fontFamily: '"Space Grotesk", sans-serif', fontWeight: '700' },
  defaultRadius: 10,
  radius: { nav: '8px', card: '12px' },
  // The same width as Tailwind's `sm` in app.css.
  breakpoints: { sm: '45.0625em' },
  components: {
    // `ink` is for copying; `default` for everything that is not the
    // page's main action.
    Button: Button.extend({
      defaultProps: { h: 44, px: 18, fz: 15, fw: 600 },
      vars: (_, { variant, c }) => {
        const looks: Record<string, [string, string, string]> = {
          filled: ['var(--pri)', 'var(--pri)', 'var(--on)'],
          ink: ['var(--ink)', 'var(--ink)', 'var(--panel)'],
          subtle: ['transparent', 'transparent', 'var(--ink)'],
          default: ['var(--panel)', 'var(--edge)', 'var(--ink)'],
        };
        const look = looks[variant ?? 'filled'];
        if (!look) return { root: {} };
        const [bg, edge, color] = look;
        const solid = variant === 'ink' || !variant || variant === 'filled';
        return {
          root: {
            '--button-bg': bg,
            '--button-hover': solid ? `color-mix(in srgb, ${bg}, #fff 8%)` : 'var(--soft)',
            '--button-bd': `1px solid ${edge}`,
            '--button-color': c ? undefined : color,
          },
        };
      },
    }),
    ActionIcon: ActionIcon.extend({
      defaultProps: { size: 44, variant: 'subtle' },
      vars: () => ({
        root: { '--ai-color': 'currentColor', '--ai-hover': 'var(--soft)', '--ai-hover-color': 'currentColor' },
      }),
    }),
    Card: Card.extend({
      defaultProps: { radius: 'card', withBorder: true, px: 24, py: 20 },
      styles: { root: { borderColor: 'var(--card-edge, var(--line))' } },
    }),
    Input: Input.extend({
      defaultProps: { size: 'md' },
      styles: { input: { '--input-height': '48px', '--input-fz': '16px' } as object },
    }),
    InputWrapper: Input.Wrapper.extend({
      defaultProps: { errorProps: { role: 'alert' } },
      styles: {
        label: { fontWeight: 600, fontSize: 16, marginBottom: 6 },
        error: { fontWeight: 600, fontSize: 16, marginTop: 6 },
        description: { fontSize: 15, marginTop: 6 },
      },
    }),
    TextInput: TextInput.extend({ defaultProps: field }),
    Textarea: Textarea.extend({ defaultProps: field }),
    PasswordInput: PasswordInput.extend({ defaultProps: field }),
    NumberInput: NumberInput.extend({ defaultProps: field }),
    Select: Select.extend({
      defaultProps: { ...field, allowDeselect: false, comboboxProps: { shadow: 'md' } },
    }),
    SegmentedControl: SegmentedControl.extend({
      defaultProps: { withItemsBorders: false },
      styles: {
        root: { background: 'var(--soft)', border: '1px solid var(--line)', padding: 2 },
        indicator: { background: 'var(--tint)', boxShadow: 'none', borderRadius: 8 },
        label: { minHeight: 40, padding: '0 14px', fontSize: 15, display: 'grid', placeItems: 'center' },
      },
    }),
    Checkbox: Checkbox.extend({
      defaultProps: { size: 'md' },
      styles: { body: { alignItems: 'center', minHeight: 44 }, label: { fontSize: 16 } },
    }),
    Switch: Switch.extend({ defaultProps: { size: 'lg' } }),
    Drawer: Drawer.extend({
      defaultProps: { position: 'right', size: 460, padding: 24, radius: 0 },
      styles: { title: { fontFamily: '"Space Grotesk", sans-serif', fontWeight: 700, fontSize: 24 } },
    }),
    Modal: Modal.extend({ defaultProps: { size: 380, padding: 24, centered: true, radius: 'card' } }),
    Table: Table.extend({
      defaultProps: { verticalSpacing: 14, horizontalSpacing: 16, fz: 15 },
      styles: { th: { color: 'var(--mut)', fontSize: 13, fontWeight: 600, background: 'var(--bg)' } },
    }),
    Title: Title.extend({ defaultProps: { fz: 30, lh: 1.2 } }),
  },
});

const shared = {
  '--mantine-color-body': 'var(--panel)',
  '--mantine-color-text': 'var(--ink)',
  '--mantine-color-dimmed': 'var(--mut)',
  '--mantine-color-placeholder': 'var(--mut)',
  '--mantine-color-error': 'var(--bad)',
  '--mantine-color-default': 'var(--panel)',
  '--mantine-color-default-hover': 'var(--soft)',
  '--mantine-color-default-color': 'var(--ink)',
  '--mantine-color-default-border': 'var(--edge)',
  '--mantine-color-anchor': 'var(--pri)',
};

export const variables: CSSVariablesResolver = () => ({ variables: {}, light: shared, dark: shared });
