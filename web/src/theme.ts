import {
  ActionIcon,
  Button,
  Card,
  Checkbox,
  createTheme,
  type CSSVariablesResolver,
  Drawer,
  Input,
  Menu,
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
  Tooltip,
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
  headings: { fontFamily: '"Space Grotesk", sans-serif', fontWeight: '600' },
  defaultRadius: 10,
  radius: { card: '16px' },
  // The same width as Tailwind's `sm` in app.css.
  breakpoints: { sm: '45.0625em' },
  components: {
    // `ink` is for copying; `default` for everything that is not the
    // page's main action.
    Button: Button.extend({
      defaultProps: { h: { base: 44, sm: 40 }, px: 16, fz: 15, fw: 600 },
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
      defaultProps: { size: 40, variant: 'subtle' },
      vars: () => ({
        root: { '--ai-color': 'currentColor', '--ai-hover': 'var(--soft)', '--ai-hover-color': 'currentColor' },
      }),
    }),
    Card: Card.extend({
      defaultProps: { radius: 'card', withBorder: true, px: 24, py: 20 },
      styles: { root: { borderColor: 'var(--card-edge, var(--line))', boxShadow: 'var(--lift)' } },
    }),
    Input: Input.extend({
      defaultProps: { size: 'md' },
      styles: { input: { '--input-height': '44px', '--input-fz': 'var(--text)' } as object },
    }),
    InputWrapper: Input.Wrapper.extend({
      defaultProps: { errorProps: { role: 'alert' } },
      styles: {
        label: { fontWeight: 600, fontSize: 15, marginBottom: 6 },
        error: { fontWeight: 600, fontSize: 15, marginTop: 6 },
        description: { fontSize: 14, marginTop: 6 },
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
        root: { background: 'var(--soft)', padding: 3 },
        indicator: { background: 'var(--thumb)', boxShadow: '0 1px 2px rgb(0 0 0 / 0.1)', borderRadius: 8 },
        label: { minHeight: 38, padding: '0 14px', fontSize: 15, display: 'grid', placeItems: 'center' },
      },
    }),
    Checkbox: Checkbox.extend({
      defaultProps: { size: 'md' },
      styles: { body: { alignItems: 'center', minHeight: 40 }, label: { fontSize: 'var(--text)' } },
    }),
    Switch: Switch.extend({ defaultProps: { size: 'md' } }),
    Drawer: Drawer.extend({
      defaultProps: { position: 'right', size: 460, padding: 24, radius: 0 },
      styles: { title: { fontFamily: '"Space Grotesk", sans-serif', fontWeight: 600, fontSize: 22 } },
    }),
    Modal: Modal.extend({ defaultProps: { size: 380, padding: 24, centered: true, radius: 'card' } }),
    Menu: Menu.extend({
      defaultProps: { radius: 14, shadow: 'lg', position: 'bottom-end', offset: 6, width: 260 },
      styles: {
        dropdown: { padding: 6, borderColor: 'var(--line)' },
        item: { minHeight: 42, padding: '8px 10px', borderRadius: 9, fontSize: 15 },
        divider: { margin: '6px 0', borderColor: 'var(--line)' },
      },
    }),
    Tooltip: Tooltip.extend({
      defaultProps: { offset: 10, openDelay: 150 },
      styles: { tooltip: { background: 'var(--ink)', color: 'var(--panel)', fontSize: 14, fontWeight: 500, borderRadius: 8 } },
    }),
    Table: Table.extend({
      defaultProps: { verticalSpacing: 14, horizontalSpacing: 16, fz: 15 },
      styles: {
        table: { '--table-border-color': 'var(--line)' } as object,
        th: { color: 'var(--mut)', fontSize: 13, fontWeight: 500, background: 'var(--panel)' },
      },
    }),
    Title: Title.extend({ defaultProps: { fz: 26, lh: 1.25, lts: '-0.01em' } }),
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

// Cards, menus and fields take these in the dark, whatever is set above.
const dark = {
  ...shared,
  '--mantine-color-dark-4': 'var(--edge)',
  '--mantine-color-dark-5': 'var(--soft)',
  '--mantine-color-dark-6': 'var(--panel)',
};

export const variables: CSSVariablesResolver = () => ({ variables: {}, light: shared, dark });
