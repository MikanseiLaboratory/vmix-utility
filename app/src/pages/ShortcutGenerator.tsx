import { useState, useMemo, useCallback, memo, useRef, useEffect, useTransition, forwardRef, type ComponentType, type HTMLAttributes } from 'react';
import type { TFunction } from 'i18next';
import { useTranslation } from 'react-i18next';
import { openUrl } from '@tauri-apps/plugin-opener';
import { useVMixStatus } from '../hooks/useVMixStatus';
import { useConnectionSelection } from '../hooks/useConnectionSelection';
import { useUISettings, getDensitySpacing } from '../hooks/useUISettings.tsx';
import { FixedSizeList, type ListChildComponentProps, type FixedSizeListProps } from 'react-window';
import ConnectionSelector from '../components/ConnectionSelector';
import ValueOperatorSelect from '../components/ValueOperatorSelect';
import { composeValue, encodeValue, splitOperator, type ValueOperator } from '../utils/queryValue';
import Accordion from '@mui/material/Accordion';
import AccordionDetails from '@mui/material/AccordionDetails';
import AccordionSummary from '@mui/material/AccordionSummary';
import Alert from '@mui/material/Alert';
import Autocomplete from '@mui/material/Autocomplete';
import Box from '@mui/material/Box';
import Button from '@mui/material/Button';
import ButtonGroup from '@mui/material/ButtonGroup';
import Chip from '@mui/material/Chip';
import Divider from '@mui/material/Divider';
import FormControl from '@mui/material/FormControl';
import IconButton from '@mui/material/IconButton';
import InputAdornment from '@mui/material/InputAdornment';
import InputLabel from '@mui/material/InputLabel';
import MenuItem from '@mui/material/MenuItem';
import Paper from '@mui/material/Paper';
import Select from '@mui/material/Select';
import { useToast, ToastSnackbar } from '../hooks/useToast';
import Table from '@mui/material/Table';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableContainer from '@mui/material/TableContainer';
import TableHead from '@mui/material/TableHead';
import TableRow from '@mui/material/TableRow';
import TextField from '@mui/material/TextField';
import Typography from '@mui/material/Typography';
import CodeIcon from '@mui/icons-material/Code';
import PlayArrowIcon from '@mui/icons-material/PlayArrow';
import AddIcon from '@mui/icons-material/Add';
import DeleteIcon from '@mui/icons-material/Delete';
import ContentCopyIcon from '@mui/icons-material/ContentCopy';
import OpenInBrowserIcon from '@mui/icons-material/OpenInBrowser';
import ExpandMoreIcon from '@mui/icons-material/ExpandMore';
import shortcuts from '../assets/shortcuts.json';

interface VmixInput {
  key: string;
  number: number;
  title: string;
  input_type: string;
  state: string;
  short_title?: string;
}

interface QueryParam {
  id: number;
  key: string;
  value: string;
  /** Relative operator: '' (absolute), '+' (`+=`) or '-' (`-=`). */
  operator: ValueOperator;
}

interface Input {
  id: number;
  number: number;
  title: string;
  functionName: string;
  queryParams: QueryParam[];
}

interface ShortcutData {
  Name: string;
  Description: string;
  Parameters: Array<string> | null;
}

type VirtualizedInputItemData = {
  filteredInputs: Input[];
  vmixInputsByNumber: Map<number, VmixInput>;
  selectedConnection: string;
  showToast: (message: string, severity?: 'success' | 'error' | 'info') => void;
  onTryCommand: (input: Input) => void | Promise<void>;
  lastClickedInputId: number | null;
  onInputClick: (inputId: number) => void;
  spacing: ReturnType<typeof getDensitySpacing>;
  t: TFunction;
};

/** `react-window` class types vs React 18 JSX (refs) — align for TS */
const VirtualizedInputList = FixedSizeList as unknown as ComponentType<
  FixedSizeListProps<VirtualizedInputItemData>
>;

/** Extra scrollable space after the last row so the toast does not cover TRY/Copy. */
const LIST_BOTTOM_PADDING_PX = 48;

const VirtualizedListInnerElement = forwardRef<HTMLDivElement, HTMLAttributes<HTMLDivElement>>(
  function VirtualizedListInnerElement({ style, ...rest }, ref) {
    const heightValue = style?.height;
    const baseHeight =
      typeof heightValue === 'number'
        ? heightValue
        : parseFloat(String(heightValue ?? 0)) || 0;

    return (
      <div
        ref={ref}
        style={{
          ...style,
          height: baseHeight + LIST_BOTTOM_PADDING_PX,
        }}
        {...rest}
      />
    );
  }
);


function buildShortcutUrl(connection: string, input: Input): string {
  if (!connection) return '';
  let url = `http://${connection}:8088/api?Function=${input.functionName}`;
  for (const param of input.queryParams) {
    // Relative values (`+=1000`) must be percent-encoded here: a literal
    // `+=` is decoded to a space and vMix answers "Invalid Parameters".
    url += `&${param.key}=${encodeValue(param.value, param.operator)}`;
  }
  return url;
}

function buildShortcutScript(input: Input): string {
  let script = `Function=${input.functionName}`;
  for (const param of input.queryParams) {
    // The Script API takes the raw value (`Value=+=1000`), not a URL.
    script += `&${param.key}=${composeValue(param.value, param.operator)}`;
  }
  return script;
}

type InputPickerItemData = {
  inputs: Input[];
  vmixInputsByNumber: Map<number, VmixInput>;
  selectedId: number | null;
  onSelect: (inputId: number) => void;
  spacing: ReturnType<typeof getDensitySpacing>;
};

const InputPickerItem = memo((props: ListChildComponentProps<InputPickerItemData>) => {
  const { index, style, data } = props;
  const { inputs, vmixInputsByNumber, selectedId, onSelect, spacing } = data;
  const input = inputs[index];
  const vmixInput = vmixInputsByNumber.get(input.number);
  const isSelected = input.id === selectedId;
  const name = vmixInput?.short_title || vmixInput?.title || '';

  return (
    <div style={style}>
      <Box
        sx={{
          display: 'flex',
          alignItems: 'center',
          gap: spacing.spacing,
          px: spacing.listItemPadding * 2,
          py: spacing.listItemPadding * 0.5,
          minHeight: spacing.itemHeight,
          boxSizing: 'border-box',
          bgcolor: isSelected ? 'action.selected' : 'transparent',
          cursor: 'pointer',
          '&:hover': { bgcolor: isSelected ? 'action.selected' : 'action.hover' },
        }}
        onClick={() => onSelect(input.id)}
      >
        <Typography
          variant="caption"
          color="text.secondary"
          sx={{ minWidth: 26, textAlign: 'right', fontVariantNumeric: 'tabular-nums' }}
        >
          {input.number}
        </Typography>
        <Typography
          variant="body2"
          noWrap
          title={name}
          sx={{ minWidth: 0, fontSize: spacing.fontSize, lineHeight: spacing.lineHeight }}
        >
          {name}
        </Typography>
      </Box>
    </div>
  );
});

InputPickerItem.displayName = 'InputPickerItem';

const InputPickerList = FixedSizeList as unknown as ComponentType<
  FixedSizeListProps<InputPickerItemData>
>;

// Virtualized row component for react-window
const VirtualizedInputItem = memo((props: ListChildComponentProps<VirtualizedInputItemData>) => {
  const { index, style, data } = props;
  const { filteredInputs, vmixInputsByNumber, selectedConnection, showToast, onTryCommand, lastClickedInputId, onInputClick, spacing, t } = data;
  const input = filteredInputs[index];
  const vmixInput = vmixInputsByNumber.get(input.number);
  const isLastItem = index === filteredInputs.length - 1;
  const isSpecialInput = input.id < 0;
  const isHighlighted = lastClickedInputId === input.id;
  const generateUrl = useCallback(
    (input: Input) => buildShortcutUrl(selectedConnection, input),
    [selectedConnection],
  );

  const generateScript = useCallback((input: Input) => buildShortcutScript(input), []);

  const openTallyInBrowser = useCallback(async (e: React.MouseEvent, input: Input) => {
    e.stopPropagation();
    onInputClick(input.id);
    try {
      const inputKey = input.queryParams.find(param => param.key === 'Input')?.value;
      if (!inputKey) {
        showToast(t('shortcut.inputKeyNotFound'), 'error');
        return;
      }
      await openUrl(`http://${selectedConnection}:8088/tally/?key=${inputKey}`);
      showToast(t('shortcut.tallyOpened'), 'info');
    } catch (error) {
      console.error('Failed to open tally URL:', error);
      showToast(t('shortcut.tallyOpenFailed'), 'error');
    }
  }, [showToast, selectedConnection, onInputClick, t]);

  const handleCopyUrl = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    onInputClick(input.id);
    navigator.clipboard.writeText(generateUrl(input));
    showToast(t('shortcut.urlCopied'));
  }, [input, generateUrl, showToast, onInputClick, t]);

  const handleCopyScript = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    onInputClick(input.id);
    navigator.clipboard.writeText(generateScript(input));
    showToast(t('shortcut.scriptCopied'));
  }, [input, generateScript, showToast, onInputClick, t]);

  const handleTryCommand = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    onInputClick(input.id);
    onTryCommand(input);
  }, [input, onTryCommand, onInputClick]);

  const handleCopyKey = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    onInputClick(input.id);
    if (!vmixInput?.key) {
      showToast(t('shortcut.inputKeyNotFound'), 'error');
      return;
    }
    navigator.clipboard.writeText(vmixInput.key);
    showToast(t('shortcut.inputKeyCopied'));
  }, [vmixInput, showToast, onInputClick, input.id, t]);

  return (
    <div style={style as React.CSSProperties}>
      <Box 
        sx={{ 
          px: spacing.listItemPadding,
          py: spacing.listItemPadding * 0.5,
          display: 'flex', 
          alignItems: 'center', 
          gap: spacing.spacing,
          flexWrap: 'nowrap',
          minHeight: spacing.itemHeight,
          boxSizing: 'border-box',
          bgcolor: isHighlighted ? 'action.selected' : 'transparent',
          cursor: 'pointer',
          transition: 'background-color 0.2s ease'
        }}
        onClick={() => onInputClick(input.id)}
      >
        {/* Input Info */}
        <Box sx={{ 
          minWidth: '140px', 
          maxWidth: '200px', 
          overflow: 'hidden',
          flexShrink: 0,
        }}>
          <Typography 
            variant="body2" 
            fontWeight="medium"
            sx={{
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
              fontSize: spacing.fontSize,
              lineHeight: spacing.lineHeight,
            }}
            title={isSpecialInput ? input.title.replace(`${input.functionName} to `, '') : t('shortcut.inputLine', { num: input.number, name: vmixInput?.short_title || vmixInput?.title || t('shortcut.unknownInput') })}
          >
            {isSpecialInput ? input.title.replace(`${input.functionName} to `, '') : t('shortcut.inputLine', { num: input.number, name: vmixInput?.short_title || vmixInput?.title || t('shortcut.unknownInput') })}
          </Typography>
          <Typography 
            variant="caption" 
            color="textSecondary"
            sx={{
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
              display: 'block',
              fontSize: `calc(${spacing.fontSize} - 0.05rem)`,
              lineHeight: spacing.lineHeight,
            }}
            title={`${input.functionName} | ${input.queryParams.map(p => `${p.key}=${composeValue(p.value, p.operator)}`).join(', ')}`}
          >
            {input.functionName} | {input.queryParams.map(p => `${p.key}=${composeValue(p.value, p.operator)}`).join(', ')}
          </Typography>
        </Box>
        
        {/* Generated URL and Actions Container */}
        <Box sx={{ 
          flex: 1, 
          minWidth: 0,
          display: 'flex',
          gap: spacing.spacing,
          alignItems: 'center'
        }}>
          {/* Generated URL */}
          <Box sx={{ 
            flex: 1, 
            minWidth: 0,
            height: '100%',
          }}>
            <Box sx={{ display: 'flex', alignItems: 'center', bgcolor: 'action.hover', borderRadius: 1, height: '100%' }}>
              <Box 
                sx={{ 
                  flex: 1, 
                  px: spacing.listItemPadding,
                  py: 0,
                  overflow: 'hidden',
                  display: 'flex',
                  alignItems: 'center',
                }}
              >
                <Typography 
                  component="pre" 
                  variant="caption" 
                  sx={{ 
                    fontFamily: 'monospace', 
                    fontSize: `calc(${spacing.fontSize} - 0.05rem)`,
                    whiteSpace: 'nowrap',
                    margin: 0,
                    lineHeight: spacing.lineHeight,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                  }}
                >
                  {generateUrl(input)}
                </Typography>
              </Box>
              <IconButton
                size={spacing.iconSize}
                onClick={(e) => handleCopyUrl(e)}
                aria-label={t('shortcut.copyUrl')}
                sx={{
                  p: spacing.listItemPadding,
                  flexShrink: 0,
                  minWidth: spacing.itemHeight,
                  minHeight: spacing.itemHeight,
                }}
              >
                <ContentCopyIcon fontSize={spacing.iconSize} />
              </IconButton>
            </Box>
          </Box>
          
          {/* Action Buttons */}
          <Box sx={{ flexShrink: 0, ml: spacing.spacing }}>
            <ButtonGroup 
              variant="outlined" 
              size="small"
              sx={{ 
                '& .MuiButton-root': { 
                  minWidth: 'auto', 
                  px: 0.75,
                  py: 0.25,
                  minHeight: 26,
                  fontSize: '0.6875rem',
                  lineHeight: 1.2,
                  textTransform: 'none',
                  '& .MuiButton-startIcon': {
                    marginRight: 0.375,
                    marginLeft: -0.125,
                    '& > *:nth-of-type(1)': {
                      fontSize: '0.875rem',
                    },
                  },
                },
              }}
            >
              <Button
                startIcon={<CodeIcon />}
                onClick={(e) => handleCopyScript(e)}
                size="small"
              >
                {t('shortcut.script')}
              </Button>
              <Button
                startIcon={<OpenInBrowserIcon />}
                onClick={(e) => openTallyInBrowser(e, input)}
                size="small"
                disabled={isSpecialInput}
              >
                {t('shortcut.tally')}
              </Button>
              <Button
                startIcon={<ContentCopyIcon />}
                onClick={(e) => handleCopyKey(e)}
                size="small"
                disabled={isSpecialInput}
              >
                {t('shortcut.keyBtn')}
              </Button>
              <Button
                startIcon={<PlayArrowIcon />}
                color="primary"
                onClick={(e) => handleTryCommand(e)}
                size="small"
              >
                {t('shortcut.try')}
              </Button>
            </ButtonGroup>
          </Box>
        </Box>
      </Box>
      {!isLastItem ? <Divider /> : null}
    </div>
  );
});

VirtualizedInputItem.displayName = 'VirtualizedInputItem';

const ShortcutGenerator = () => {
  const { t } = useTranslation();
  const { uiDensity } = useUISettings();
  const spacing = getDensitySpacing(uiDensity);
  
  // Process shortcuts data
  const shortcutsData: ShortcutData[] = Array.isArray(shortcuts) ? shortcuts : [];
  
  const { inputs: vmixStatusInputs, connections } = useVMixStatus();
  
  // Use optimized connection selection hook
  const { selectedConnection, setSelectedConnection } = useConnectionSelection();
  const { sendVMixFunction } = useVMixStatus();
  
  // Derive vmixInputs directly from context
  const vmixInputs = useMemo(() => {
    return selectedConnection ? (vmixStatusInputs[selectedConnection] || []) : [];
  }, [selectedConnection, vmixStatusInputs]);

  const vmixInputsByNumber = useMemo(() => {
    const map = new Map<number, VmixInput>();
    for (const input of vmixInputs) {
      map.set(input.number, input);
    }
    return map;
  }, [vmixInputs]);

  const [, startTransition] = useTransition();

  // Get suggestions for parameter value based on parameter key
  const getParameterValueSuggestions = useCallback((paramKey: string): Array<{ value: string; label: string }> => {
    const key = paramKey.toLowerCase();
    
    // Input parameter - suggest vMix inputs (key, number, title)
    if (key === 'input') {
      const suggestions: Array<{ value: string; label: string }> = [];
      vmixInputs.forEach(input => {
        // Format: "Input N: INPUT_NAME"
        const label = t('shortcut.inputLine', { num: input.number, name: input.short_title || input.title });
        suggestions.push({ value: input.key, label }); // UUID
        suggestions.push({ value: input.number.toString(), label }); // Number
        if (input.short_title && input.short_title !== input.title) {
          suggestions.push({ value: input.short_title, label });
        }
        if (input.title !== input.short_title) {
          suggestions.push({ value: input.title, label });
        }
      });
      // Add special inputs
      suggestions.push(
        { value: '0', label: t('shortcut.inputPreview') },
        { value: '-1', label: t('shortcut.inputProgram') },
        { value: 'Dynamic1', label: t('shortcut.dynamicRaw1') },
        { value: 'Dynamic2', label: t('shortcut.dynamicRaw2') },
        { value: 'Dynamic3', label: t('shortcut.dynamicRaw3') },
        { value: 'Dynamic4', label: t('shortcut.dynamicRaw4') }
      );
      return suggestions;
    }
    
    // Mix parameter: vMix HTTP API uses 0-based index (Mix N in UI → Mix=N-1 in query).
    // Fixed range 2–16 regardless of connection/input state.
    if (key === 'mix') {
      const suggestions: Array<{ value: string; label: string }> = [];
      for (let i = 2; i <= 16; i++) {
        suggestions.push({ value: (i - 1).toString(), label: t('shortcut.mixN', { n: i }) });
      }
      return suggestions;
    }
    
    // Duration parameter - suggest common durations (milliseconds)
    if (key === 'duration') {
      return [
        { value: '500', label: '500ms' },
        { value: '1000', label: '1000ms' },
        { value: '1500', label: '1500ms' },
        { value: '2000', label: '2000ms' },
        { value: '3000', label: '3000ms' },
        { value: '5000', label: '5000ms' },
        { value: '10000', label: '10000ms' }
      ];
    }
    
    // No suggestions for other parameters
    return [];
  }, [vmixInputs, t]);

  // Check if parameter value should be numeric
  const isNumericParameter = useCallback((paramKey: string): boolean => {
    const key = paramKey.toLowerCase();
    return key === 'mix' || key === 'duration' || key.includes('volume') || key.includes('gain');
  }, []);
  const { toast, showToast, hideToast } = useToast();
  const [inputTypeFilter, setInputTypeFilter] = useState<string>('All');
  
  // Selected target input (also used as the row highlight)
  const [lastClickedInputId, setLastClickedInputId] = useState<number | null>(null);

  // Pane filters
  const [functionSearch, setFunctionSearch] = useState('');
  const [inputSearch, setInputSearch] = useState('');
  const [functionVisibleLimit, setFunctionVisibleLimit] = useState(60);

  // Height of the virtualized input picker
  const pickerContainerRef = useRef<HTMLDivElement>(null);
  const [pickerHeight, setPickerHeight] = useState(420);
  
  // Shared function configuration
  const [sharedFunctionName, setSharedFunctionName] = useState('PreviewInput');
  const [sharedQueryParams, setSharedQueryParams] = useState<QueryParam[]>([]);


  // Generate shortcuts directly with useMemo for performance - no separate state needed
  const inputs = useMemo(() => {
    const specialInputs: Input[] = [];
    
    // Add special input types at the beginning
    const specialTypes = [
      { type: 'None', value: '', title: t('shortcut.specialNone') },
      { type: 'Preview', value: '0', title: t('shortcut.specialPreview') },
      { type: 'Program', value: '-1', title: t('shortcut.specialProgram') },
      { type: 'Dynamic1', value: 'Dynamic1', title: t('shortcut.specialDynamic1') },
      { type: 'Dynamic2', value: 'Dynamic2', title: t('shortcut.specialDynamic2') },
      { type: 'Dynamic3', value: 'Dynamic3', title: t('shortcut.specialDynamic3') },
      { type: 'Dynamic4', value: 'Dynamic4', title: t('shortcut.specialDynamic4') }
    ];
    
    specialTypes.forEach((special, index) => {
      const queryParams: QueryParam[] = [];
      
      // Add Input param only if not 'None'
      if (special.type !== 'None') {
        queryParams.push({ id: 1, key: 'Input', value: special.value, operator: '' });
      }
      
      // Add shared query params
      queryParams.push(...sharedQueryParams.map(param => ({ ...param, id: param.id + 1000 })));

      specialInputs.push({
        id: -(index + 1), // Use negative IDs for special inputs
        number: -1,
        title: `${sharedFunctionName} to ${special.title}`,
        functionName: sharedFunctionName,
        queryParams
      });
    });
    
    if (vmixInputs.length === 0) return specialInputs;
    
    // Add regular inputs
    const regularInputs = vmixInputs.map((input, index) => {
      const queryParams: QueryParam[] = [
        { id: 1, key: 'Input', value: input.key, operator: '' },
        ...sharedQueryParams.map(param => ({ ...param, id: param.id + 1000 }))
      ];

      return {
        id: index + 1,
        number: input.number,
        title: `${sharedFunctionName} to ${input.short_title || input.title}`,
        functionName: sharedFunctionName,
        queryParams
      };
    });
    
    return [...specialInputs, ...regularInputs];
  }, [vmixInputs, sharedFunctionName, sharedQueryParams, t]);

  // Reset filter when connection changes - memoized to avoid re-renders  
  const effectiveInputTypeFilter = useMemo(() => {
    return selectedConnection ? inputTypeFilter : 'All';
  }, [selectedConnection, inputTypeFilter]);

  // State for new query param
  const [newParamKey, setNewParamKey] = useState('');
  const [newParamValue, setNewParamValue] = useState('');
  const [newParamOperator, setNewParamOperator] = useState<ValueOperator>('');

  const handleNewParamValueChange = useCallback((rawValue: string) => {
    const parsed = splitOperator(rawValue);
    if (parsed.operator) {
      setNewParamOperator(parsed.operator);
      setNewParamValue(parsed.value);
      return;
    }
    setNewParamValue(rawValue);
  }, []);

  const handleAddSharedParam = useCallback(() => {
    if (newParamKey && newParamValue) {
      startTransition(() => {
        setSharedQueryParams(prev => {
          const newId = prev.length > 0 ? Math.max(...prev.map(p => p.id)) + 1 : 1;
          return [...prev, { id: newId, key: newParamKey, value: newParamValue, operator: newParamOperator }];
        });
      });

      setNewParamKey('');
      setNewParamValue('');
      setNewParamOperator('');
    }
  }, [newParamKey, newParamValue, newParamOperator, startTransition]);

  const handleDeleteSharedParam = useCallback((paramId: number) => {
    startTransition(() => {
      setSharedQueryParams(prev => prev.filter(param => param.id !== paramId));
    });
  }, [startTransition]);

  const handleSharedParamKeyChange = useCallback((paramId: number, key: string) => {
    startTransition(() => {
      setSharedQueryParams(prev => prev.map(param =>
        param.id === paramId
          ? { ...param, key }
          : param
      ));
    });
  }, [startTransition]);

  const handleSharedParamValueChange = useCallback((paramId: number, rawValue: string) => {
    // A pasted/typed `+=` / `-=` prefix moves into the operator control so the
    // same value can round-trip through the URL builder.
    const parsed = splitOperator(rawValue);
    startTransition(() => {
      setSharedQueryParams(prev => prev.map(param => {
        if (param.id !== paramId) {
          return param;
        }
        return parsed.operator
          ? { ...param, value: parsed.value, operator: parsed.operator }
          : { ...param, value: rawValue };
      }));
    });
  }, [startTransition]);

  const handleSharedParamOperatorChange = useCallback((paramId: number, operator: ValueOperator) => {
    startTransition(() => {
      setSharedQueryParams(prev => prev.map(param =>
        param.id === paramId
          ? { ...param, operator }
          : param
      ));
    });
  }, [startTransition]);

  // Apply queries from scraper data
  const handleApplyQueries = useCallback(() => {
    const activeFunctionName = sharedFunctionName;
    if (!activeFunctionName) {
      showToast(t('shortcut.selectFunctionFirst'), 'error');
      return;
    }

    const selectedShortcut = shortcutsData.find(s => s.Name === activeFunctionName);
    if (!selectedShortcut) {
      showToast(t('shortcut.functionNotInScraper'), 'error');
      return;
    }

    if (!selectedShortcut.Parameters || selectedShortcut.Parameters.length === 0) {
      showToast(t('shortcut.noParamsForFunction'), 'info');
      return;
    }

    // Get existing parameter keys
    const existingKeys = new Set(sharedQueryParams.map(p => p.key));
    
    // Add new parameters that don't already exist
    const newParams: QueryParam[] = [];
    let nextId = sharedQueryParams.length > 0
      ? Math.max(...sharedQueryParams.map(p => p.id)) + 1
      : 1;

    selectedShortcut.Parameters.forEach(paramKey => {
      // Input is auto-added per input row; skip when applying scraper params
      if (paramKey.toLowerCase() === 'input') {
        return;
      }
      if (!existingKeys.has(paramKey)) {
        newParams.push({
          id: nextId++,
          key: paramKey,
          value: '',
          operator: ''
        });
      }
    });

    if (newParams.length === 0) {
      showToast(t('shortcut.allParamsAdded'), 'info');
      return;
    }

    startTransition(() => {
      setSharedQueryParams(prev => [...prev, ...newParams]);
    });
    showToast(t('shortcut.addedParams', { count: newParams.length }), 'success');
  }, [sharedFunctionName, shortcutsData, sharedQueryParams, t, startTransition, showToast]);

  // Get unique input types from vmixInputs - memoized for performance
  const availableInputTypes = useMemo(() => {
    const types = [...new Set(vmixInputs.map(input => input.input_type))]
      .filter(type => type && type !== 'Unknown')
      .sort();
    return ['All', ...types];
  }, [vmixInputs]);

  // Separate special inputs and regular inputs
  const { specialInputs, regularInputs } = useMemo(() => {
    const special = inputs.filter(input => input.id < 0);
    const regular = inputs.filter(input => input.id > 0);
    return { specialInputs: special, regularInputs: regular };
  }, [inputs]);

  // Filter regular inputs based on selected type
  const filteredRegularInputs = useMemo(() => {
    if (effectiveInputTypeFilter === 'All') {
      return regularInputs;
    }
    return regularInputs.filter(input => {
      const vmixInput = vmixInputsByNumber.get(input.number);
      return vmixInput?.input_type === effectiveInputTypeFilter;
    });
  }, [regularInputs, effectiveInputTypeFilter, vmixInputsByNumber]);

  const inputTypeCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const input of regularInputs) {
      const type = vmixInputsByNumber.get(input.number)?.input_type;
      if (type) {
        counts.set(type, (counts.get(type) ?? 0) + 1);
      }
    }
    return counts;
  }, [regularInputs, vmixInputsByNumber]);
  
  // Special targets first, then the type-filtered inputs
  const filteredInputs = useMemo(
    () => [...specialInputs, ...filteredRegularInputs],
    [specialInputs, filteredRegularInputs],
  );

  // Function catalog filtered by the search box
  const filteredFunctions = useMemo(() => {
    const term = functionSearch.trim().toLowerCase();
    if (!term) return shortcutsData;
    return shortcutsData.filter(shortcut =>
      shortcut.Name.toLowerCase().includes(term)
      || (shortcut.Description ?? '').toLowerCase().includes(term),
    );
  }, [shortcutsData, functionSearch]);

  const visibleFunctions = useMemo(
    () => filteredFunctions.slice(0, functionVisibleLimit),
    [filteredFunctions, functionVisibleLimit],
  );

  // Input picker rows filtered by the input search box
  const pickerInputs = useMemo(() => {
    const term = inputSearch.trim().toLowerCase();
    if (!term) return filteredRegularInputs;
    return filteredRegularInputs.filter(input => {
      const vmixInput = vmixInputsByNumber.get(input.number);
      const name = `${vmixInput?.title ?? ''} ${vmixInput?.short_title ?? ''}`.toLowerCase();
      return name.includes(term)
        || input.number.toString().includes(term)
        || (vmixInput?.key ?? '').toLowerCase().includes(term);
    });
  }, [filteredRegularInputs, inputSearch, vmixInputsByNumber]);

  // Target of the builder: the highlighted row, otherwise the first input
  const selectedInput = useMemo(() => {
    return filteredInputs.find(input => input.id === lastClickedInputId)
      ?? filteredRegularInputs[0]
      ?? filteredInputs[0]
      ?? null;
  }, [filteredInputs, filteredRegularInputs, lastClickedInputId]);

  const selectedVmixInput = selectedInput
    ? vmixInputsByNumber.get(selectedInput.number)
    : undefined;
  const isSelectedSpecial = (selectedInput?.id ?? 0) < 0;
  const selectedInputLabel = selectedInput
    ? (isSelectedSpecial
        ? selectedInput.title.replace(`${selectedInput.functionName} to `, '')
        : t('shortcut.inputLine', {
            num: selectedInput.number,
            name: selectedVmixInput?.short_title || selectedVmixInput?.title || t('shortcut.unknownInput'),
          }))
    : t('shortcut.selectInputHint');
  const selectedUrl = selectedInput && selectedConnection
    ? buildShortcutUrl(selectedConnection, selectedInput)
    : '';
  const selectedScript = selectedInput ? buildShortcutScript(selectedInput) : '';

  const generateParamsObject = useCallback((input: Input) => {
    const params: { [key: string]: string } = {};
    input.queryParams.forEach(param => {
      params[param.key] = composeValue(param.value, param.operator);
    });
    return params;
  }, []);

  const tryCommand = useCallback(async (input: Input) => {
    if (!selectedConnection) {
      showToast(t('shortcut.selectConnectionFirst'), 'error');
      return;
    }

    try {
      const params = generateParamsObject(input);
      await sendVMixFunction(selectedConnection, input.functionName, Object.keys(params).length > 0 ? params : undefined);
      showToast(t('shortcut.commandSent', { name: input.functionName }), 'success');
    } catch (error) {
      console.error('Failed to send command:', error);
      showToast(t('shortcut.commandFailed', { error: String(error) }), 'error');
    }
  }, [selectedConnection, generateParamsObject, showToast, t]);
  
  // Handle input click to set the builder target and row highlight
  const handleInputClick = useCallback((inputId: number) => {
    setLastClickedInputId(inputId);
  }, []);

  const copySelectedUrl = useCallback(() => {
    if (!selectedUrl) return;
    void navigator.clipboard.writeText(selectedUrl);
    showToast(t('shortcut.urlCopied'));
  }, [selectedUrl, showToast, t]);

  const copySelectedScript = useCallback(() => {
    if (!selectedScript) return;
    void navigator.clipboard.writeText(selectedScript);
    showToast(t('shortcut.scriptCopied'));
  }, [selectedScript, showToast, t]);

  const copySelectedKey = useCallback(() => {
    if (!selectedVmixInput?.key) {
      showToast(t('shortcut.inputKeyNotFound'), 'error');
      return;
    }
    void navigator.clipboard.writeText(selectedVmixInput.key);
    showToast(t('shortcut.inputKeyCopied'));
  }, [selectedVmixInput, showToast, t]);

  const openSelectedTally = useCallback(() => {
    if (!selectedInput || isSelectedSpecial || !selectedConnection) return;
    const inputKey = selectedInput.queryParams.find(param => param.key === 'Input')?.value;
    if (!inputKey) {
      showToast(t('shortcut.inputKeyNotFound'), 'error');
      return;
    }
    void openUrl(`http://${selectedConnection}:8088/tally/?key=${inputKey}`)
      .then(() => showToast(t('shortcut.tallyOpened'), 'info'))
      .catch(error => {
        console.error('Failed to open tally URL:', error);
        showToast(t('shortcut.tallyOpenFailed'), 'error');
      });
  }, [selectedInput, isSelectedSpecial, selectedConnection, showToast, t]);

  const trySelected = useCallback(() => {
    if (!selectedInput) return;
    void tryCommand(selectedInput);
  }, [selectedInput, tryCommand]);

  const batchItemData = useMemo(() => ({
    filteredInputs,
    vmixInputsByNumber,
    selectedConnection,
    showToast,
    onTryCommand: tryCommand,
    lastClickedInputId: selectedInput?.id ?? null,
    onInputClick: handleInputClick,
    spacing,
    t,
  }), [filteredInputs, vmixInputsByNumber, selectedConnection, showToast, tryCommand, selectedInput?.id, handleInputClick, spacing, t]);

  const pickerItemData = useMemo(() => ({
    inputs: pickerInputs,
    vmixInputsByNumber,
    selectedId: selectedInput?.id ?? null,
    onSelect: handleInputClick,
    spacing,
  }), [pickerInputs, vmixInputsByNumber, selectedInput?.id, handleInputClick, spacing]);

  // Measure the input picker so react-window can fill the pane
  useEffect(() => {
    const element = pickerContainerRef.current;
    if (!element) return;

    const updatePickerHeight = () => {
      setPickerHeight(element.clientHeight);
    };

    updatePickerHeight();
    window.addEventListener('resize', updatePickerHeight);
    const resizeObserver = new ResizeObserver(updatePickerHeight);
    resizeObserver.observe(element);

    return () => {
      window.removeEventListener('resize', updatePickerHeight);
      resizeObserver.disconnect();
    };
  }, [connections.length, selectedConnection]);

  const specialChipLabels = [
    t('shortcut.specialNone'),
    t('shortcut.specialPreview'),
    t('shortcut.specialProgram'),
    t('shortcut.specialDynamic1'),
    t('shortcut.specialDynamic2'),
    t('shortcut.specialDynamic3'),
    t('shortcut.specialDynamic4'),
  ];
  const selectedFunctionParams = shortcutsData.find(s => s.Name === sharedFunctionName)?.Parameters ?? null;

  return (
    <Box sx={{
      p: spacing.cardPadding * 3,
      height: '100%',
      display: 'flex',
      flexDirection: 'column',
      gap: spacing.spacing * 2,
      overflow: 'hidden',
      boxSizing: 'border-box'
    }}>
      {/* Connection and filter */}
      <Paper sx={{ p: spacing.cardPadding, flexShrink: 0 }}>
        <Box sx={{ display: 'flex', gap: spacing.spacing * 2, alignItems: 'flex-start', flexWrap: 'wrap' }}>
          <ConnectionSelector
            selectedConnection={selectedConnection}
            onConnectionChange={setSelectedConnection}
            label={t('shortcut.selectConnectionLabel')}
            sx={{ flex: 1, minWidth: 250 }}
          />

          {vmixInputs.length > 0 ? (
            <FormControl sx={{ minWidth: 200 }}>
              <InputLabel id="input-type-filter-label">{t('shortcut.filterInputType')}</InputLabel>
              <Select
                labelId="input-type-filter-label"
                value={effectiveInputTypeFilter}
                label={t('shortcut.filterInputType')}
                onChange={(e) => {
                  startTransition(() => setInputTypeFilter(e.target.value as string));
                }}
                size={spacing.iconSize}
              >
                {availableInputTypes.map((type) => (
                  <MenuItem key={type} value={type}>
                    {(type === 'All' ? t('common.all') : type)} {type === 'All' ? `(${regularInputs.length})` : `(${inputTypeCounts.get(type) ?? 0})`}
                  </MenuItem>
                ))}
              </Select>
            </FormControl>
          ) : null}
        </Box>

        {connections.length === 0 ? (
          <Alert severity="info" sx={{ mt: spacing.spacing }}>
            {t('shortcut.noConnectionsAlert')}
          </Alert>
        ) : null}

        {vmixInputs.length === 0 && selectedConnection ? (
          <Typography variant="body2" color="text.secondary" sx={{ mt: spacing.spacing }}>
            {t('shortcut.loadingInputs')}
          </Typography>
        ) : null}
      </Paper>

      {connections.length === 0 ? (
        <Paper sx={{ p: spacing.cardPadding * 2, textAlign: 'center', flexShrink: 0 }}>
          <Typography variant="h6" color="textSecondary" gutterBottom>
            {t('shortcut.noConnectionsTitle')}
          </Typography>
          <Typography variant="body2" color="textSecondary">
            {t('shortcut.noConnectionsBody')}
          </Typography>
        </Paper>
      ) : (
        <Box sx={{
          flex: 1,
          minHeight: 0,
          display: 'flex',
          gap: spacing.spacing * 2,
          alignItems: 'stretch',
        }}>
          {/* Functions */}
          <Paper
            variant="outlined"
            sx={{
              width: 300,
              flexShrink: 0,
              display: 'flex',
              flexDirection: 'column',
              minHeight: 0,
              overflow: 'hidden',
            }}
          >
            <Box sx={{
              px: spacing.cardPadding * 1.5,
              py: spacing.cardPadding,
              display: 'flex',
              alignItems: 'center',
              gap: spacing.spacing,
              borderBottom: '1px solid',
              borderColor: 'divider',
              flexShrink: 0,
            }}>
              <Typography variant={spacing.headerVariant}>{t('shortcut.functionPane')}</Typography>
              <Box sx={{ flex: 1 }} />
              <Chip
                size="small"
                color="primary"
                variant="outlined"
                label={sharedFunctionName || t('shortcut.specialNone')}
                sx={{ maxWidth: 140 }}
              />
              <Chip size="small" variant="outlined" label={t('shortcut.rows', { count: filteredFunctions.length })} />
            </Box>

            <Box sx={{ p: spacing.spacing, borderBottom: '1px solid', borderColor: 'divider', flexShrink: 0 }}>
              <TextField
                fullWidth
                size="small"
                value={functionSearch}
                onChange={(e) => setFunctionSearch(e.target.value)}
                placeholder={t('shortcut.searchFunctions')}
                sx={{ mt: spacing.spacing }}
              />
            </Box>

            <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto' }}>
              {visibleFunctions.map((shortcut) => {
                const isActive = shortcut.Name === sharedFunctionName;
                return (
                  <Box
                    key={shortcut.Name}
                    onClick={() => setSharedFunctionName(shortcut.Name)}
                    sx={{
                      px: spacing.listItemPadding * 2,
                      py: spacing.listItemPadding,
                      cursor: 'pointer',
                      bgcolor: isActive ? 'action.selected' : 'transparent',
                      '&:hover': { bgcolor: isActive ? 'action.selected' : 'action.hover' },
                    }}
                  >
                    <Typography
                      variant="body2"
                      fontWeight={isActive ? 600 : 400}
                      noWrap
                      title={shortcut.Name}
                      sx={{ fontSize: spacing.fontSize, lineHeight: spacing.lineHeight }}
                    >
                      {shortcut.Name}
                    </Typography>
                    {shortcut.Description && shortcut.Description !== shortcut.Name ? (
                      <Typography
                        variant="caption"
                        color="text.secondary"
                        noWrap
                        display="block"
                        title={shortcut.Description}
                      >
                        {shortcut.Description}
                      </Typography>
                    ) : null}
                  </Box>
                );
              })}
              {filteredFunctions.length === 0 ? (
                <Box sx={{ p: spacing.spacing }}>
                  <Typography variant="caption" color="text.secondary" sx={{ display: 'block', mb: spacing.spacing }}>
                    {t('shortcut.noFunctionMatch')}
                  </Typography>
                  {functionSearch.trim() ? (
                    <Button
                      size="small"
                      variant="outlined"
                      fullWidth
                      onClick={() => setSharedFunctionName(functionSearch.trim())}
                    >
                      {t('shortcut.customFunctionUse', { name: functionSearch.trim() })}
                    </Button>
                  ) : null}
                </Box>
              ) : null}
            </Box>

            {filteredFunctions.length > visibleFunctions.length ? (
              <Box sx={{ p: spacing.spacing, borderTop: '1px solid', borderColor: 'divider', textAlign: 'center', flexShrink: 0 }}>
                <Button size="small" onClick={() => setFunctionVisibleLimit(limit => limit + 150)}>
                  {t('shortcut.showMoreFunctions')}
                </Button>
              </Box>
            ) : null}
          </Paper>

          {/* Inputs */}
          <Paper
            variant="outlined"
            sx={{
              width: 260,
              flexShrink: 0,
              display: 'flex',
              flexDirection: 'column',
              minHeight: 0,
              overflow: 'hidden',
            }}
          >
            <Box sx={{
              px: spacing.cardPadding * 1.5,
              py: spacing.cardPadding,
              display: 'flex',
              alignItems: 'center',
              gap: spacing.spacing,
              borderBottom: '1px solid',
              borderColor: 'divider',
              flexShrink: 0,
            }}>
              <Typography variant={spacing.headerVariant}>{t('shortcut.inputPane')}</Typography>
              <Box sx={{ flex: 1 }} />
              <Chip size="small" variant="outlined" label={t('shortcut.inputsCount', { count: pickerInputs.length })} />
            </Box>

            <Box sx={{ p: spacing.spacing, display: 'flex', flexWrap: 'wrap', gap: spacing.spacing * 0.5, borderBottom: '1px solid', borderColor: 'divider', flexShrink: 0 }}>
              {specialInputs.map((special, index) => {
                const isActive = selectedInput?.id === special.id;
                return (
                  <Chip
                    key={special.id}
                    size="small"
                    label={specialChipLabels[index] ?? special.title}
                    color={isActive ? 'primary' : 'default'}
                    variant={isActive ? 'filled' : 'outlined'}
                    onClick={() => handleInputClick(special.id)}
                  />
                );
              })}
            </Box>

            <Box sx={{ p: spacing.spacing, borderBottom: '1px solid', borderColor: 'divider', flexShrink: 0 }}>
              <TextField
                fullWidth
                size="small"
                value={inputSearch}
                onChange={(e) => setInputSearch(e.target.value)}
                placeholder={t('shortcut.searchInputs')}
              />
            </Box>

            <Box ref={pickerContainerRef} sx={{ flex: 1, minHeight: 0 }}>
              {pickerInputs.length > 0 ? (
                <InputPickerList
                  width="100%"
                  height={pickerHeight}
                  itemCount={pickerInputs.length}
                  itemSize={spacing.itemHeight + 8}
                  itemData={pickerItemData}
                >
                  {InputPickerItem}
                </InputPickerList>
              ) : (
                <Typography
                  variant="caption"
                  color="text.secondary"
                  sx={{ display: 'block', p: spacing.spacing, lineHeight: spacing.lineHeight }}
                >
                  {inputSearch ? t('shortcut.noInputMatch') : t('shortcut.selectInputHint')}
                </Typography>
              )}
            </Box>
          </Paper>

          {/* Builder */}
          <Paper
            variant="outlined"
            sx={{
              flex: 1,
              minWidth: 0,
              display: 'flex',
              flexDirection: 'column',
              minHeight: 0,
            }}
          >
            <Box sx={{
              px: spacing.cardPadding * 1.5,
              py: spacing.cardPadding,
              display: 'flex',
              alignItems: 'center',
              gap: spacing.spacing,
              borderBottom: '1px solid',
              borderColor: 'divider',
              flexShrink: 0,
            }}>
              <Typography variant={spacing.headerVariant}>{t('shortcut.builderPane')}</Typography>
              <Box sx={{ flex: 1 }} />
              <Button
                variant="outlined"
                size="small"
                onClick={handleApplyQueries}
                disabled={!sharedFunctionName || !selectedFunctionParams}
              >
                {t('shortcut.applyQueries')}
              </Button>
            </Box>

            <Box sx={{
              flex: 1,
              minHeight: 0,
              overflowY: 'auto',
              p: spacing.cardPadding * 1.5,
              display: 'flex',
              flexDirection: 'column',
              gap: spacing.spacing * 1.5,
            }}>
              {/* Target input */}
              <Box sx={{ display: 'flex', alignItems: 'center', gap: spacing.spacing, flexWrap: 'wrap' }}>
                <Typography variant="caption" color="text.secondary">
                  {t('shortcut.targetInput')}
                </Typography>
                <Chip size="small" label={selectedInputLabel} />
              </Box>

              {/* Query parameters */}
              <Box>
                <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', mb: spacing.spacing * 0.5 }}>
                  <Typography variant="subtitle2" color="text.secondary">
                    {t('shortcut.queryParams')}
                  </Typography>
                  {sharedQueryParams.length > 0 ? (
                    <Chip
                      label={t('shortcut.paramChip', { count: sharedQueryParams.length })}
                      size="small"
                      variant="outlined"
                    />
                  ) : null}
                </Box>

                {sharedQueryParams.length > 0 ? (
                  <TableContainer component={Paper} variant="outlined">
                    <Table size="small">
                      <TableHead>
                        <TableRow>
                          <TableCell sx={{ fontWeight: 600, width: '36%' }}>{t('shortcut.tableKey')}</TableCell>
                          <TableCell sx={{ fontWeight: 600, width: '54%' }}>{t('shortcut.tableValue')}</TableCell>
                          <TableCell sx={{ width: '10%', textAlign: 'center' }}>{t('shortcut.tableAction')}</TableCell>
                        </TableRow>
                      </TableHead>
                      <TableBody>
                        {sharedQueryParams.map((param) => (
                          <TableRow key={param.id} hover>
                            <TableCell sx={{ p: 1 }}>
                              <TextField
                                fullWidth
                                value={param.key}
                                onChange={(e) => handleSharedParamKeyChange(param.id, e.target.value)}
                                size="small"
                                placeholder={t('shortcut.paramKeyPlaceholder')}
                                variant="outlined"
                                sx={{ '& .MuiOutlinedInput-root': { fontSize: '0.875rem' } }}
                              />
                            </TableCell>
                            <TableCell sx={{ p: 1 }}>
                              {(() => {
                                const suggestions = getParameterValueSuggestions(param.key);
                                const isNumeric = isNumericParameter(param.key);
                                const isMixParam = param.key.toLowerCase() === 'mix';
                                const operatorAdornment = (
                                  <InputAdornment position="start" sx={{ mr: 0.25, ml: -0.5 }}>
                                    <ValueOperatorSelect
                                      operator={param.operator}
                                      paramKey={param.key}
                                      onChange={(operator) => handleSharedParamOperatorChange(param.id, operator)}
                                    />
                                  </InputAdornment>
                                );

                                if (suggestions.length > 0) {
                                  return (
                                    <Autocomplete
                                      freeSolo
                                      options={suggestions}
                                      getOptionLabel={(option) => {
                                        if (typeof option === 'string') return option;
                                        if (isMixParam) return option.value;
                                        return option.label || option.value;
                                      }}
                                      isOptionEqualToValue={(option, val) => {
                                        const optVal = typeof option === 'string' ? option : option.value;
                                        if (val == null) return false;
                                        if (typeof val === 'string') return optVal === val;
                                        return optVal === val.value;
                                      }}
                                      value={suggestions.find(s => s.value === param.value) || param.value}
                                      onInputChange={(_event, newValue, reason) => {
                                        if (reason === 'input') {
                                          handleSharedParamValueChange(param.id, newValue || '');
                                        } else if (reason === 'clear') {
                                          handleSharedParamValueChange(param.id, '');
                                        }
                                      }}
                                      onChange={(_event, newValue) => {
                                        if (typeof newValue === 'string') {
                                          handleSharedParamValueChange(param.id, newValue);
                                        } else if (newValue) {
                                          handleSharedParamValueChange(param.id, newValue.value);
                                        }
                                      }}
                                      renderInput={(params) => {
                                        const { inputProps, InputProps, ...textFieldParams } = params;
                                        return (
                                          <TextField
                                            {...textFieldParams}
                                            size="small"
                                            placeholder={t('shortcut.paramValuePlaceholder')}
                                            variant="outlined"
                                            type="text"
                                            slotProps={{
                                              input: {
                                                ...InputProps,
                                                startAdornment: (
                                                  <>
                                                    {operatorAdornment}
                                                    {InputProps?.startAdornment}
                                                  </>
                                                ),
                                              },
                                              htmlInput: {
                                                ...inputProps,
                                                ...(isNumeric ? { inputMode: 'numeric' as const } : {}),
                                              },
                                            }}
                                            sx={{ '& .MuiOutlinedInput-root': { fontSize: '0.875rem' } }}
                                          />
                                        );
                                      }}
                                      renderOption={(props, option) => (
                                        <Box component="li" {...props}>
                                          <Typography variant="body2">
                                            {typeof option === 'string' ? option : option.label}
                                          </Typography>
                                        </Box>
                                      )}
                                      sx={{ width: '100%' }}
                                    />
                                  );
                                }

                                return (
                                  <TextField
                                    fullWidth
                                    value={param.value}
                                    onChange={(e) => handleSharedParamValueChange(param.id, e.target.value)}
                                    size="small"
                                    placeholder={t('shortcut.paramValuePlaceholder')}
                                    variant="outlined"
                                    type={isNumeric ? 'number' : 'text'}
                                    slotProps={{ input: { startAdornment: operatorAdornment } }}
                                    sx={{ '& .MuiOutlinedInput-root': { fontSize: '0.875rem' } }}
                                  />
                                );
                              })()}
                            </TableCell>
                            <TableCell sx={{ p: 1, textAlign: 'center' }}>
                              <IconButton
                                size="small"
                                color="error"
                                onClick={() => handleDeleteSharedParam(param.id)}
                                sx={{ p: 0.5 }}
                              >
                                <DeleteIcon fontSize="small" />
                              </IconButton>
                            </TableCell>
                          </TableRow>
                        ))}
                      </TableBody>
                    </Table>
                  </TableContainer>
                ) : (
                  <Paper
                    variant="outlined"
                    sx={{ p: spacing.spacing * 2, textAlign: 'center', bgcolor: 'action.hover' }}
                  >
                    <Typography variant="body2" color="text.secondary">
                      {t('shortcut.noParamsHint')}
                    </Typography>
                  </Paper>
                )}

                {/* Add parameter */}
                <TableContainer component={Paper} variant="outlined" sx={{ mt: spacing.spacing }}>
                  <Table size="small">
                    <TableBody>
                      <TableRow>
                        <TableCell sx={{ p: 1, width: '36%' }}>
                          <TextField
                            fullWidth
                            placeholder={t('shortcut.paramKeyPlaceholder')}
                            value={newParamKey}
                            onChange={(e) => setNewParamKey(e.target.value)}
                            size="small"
                            variant="outlined"
                            sx={{ '& .MuiOutlinedInput-root': { fontSize: '0.875rem' } }}
                            onKeyPress={(e) => {
                              if (e.key === 'Enter' && newParamKey && newParamValue) {
                                handleAddSharedParam();
                              }
                            }}
                          />
                        </TableCell>
                        <TableCell sx={{ p: 1, width: '54%' }}>
                          {(() => {
                            const suggestions = getParameterValueSuggestions(newParamKey);
                            const isNumeric = isNumericParameter(newParamKey);
                            const isMixParam = newParamKey.toLowerCase() === 'mix';
                            const operatorAdornment = (
                              <InputAdornment position="start" sx={{ mr: 0.25, ml: -0.5 }}>
                                <ValueOperatorSelect
                                  operator={newParamOperator}
                                  paramKey={newParamKey}
                                  onChange={setNewParamOperator}
                                />
                              </InputAdornment>
                            );

                            if (suggestions.length > 0) {
                              return (
                                <Autocomplete
                                  freeSolo
                                  options={suggestions}
                                  getOptionLabel={(option) => {
                                    if (typeof option === 'string') return option;
                                    if (isMixParam) return option.value;
                                    return option.label || option.value;
                                  }}
                                  isOptionEqualToValue={(option, val) => {
                                    const optVal = typeof option === 'string' ? option : option.value;
                                    if (val == null) return false;
                                    if (typeof val === 'string') return optVal === val;
                                    return optVal === val.value;
                                  }}
                                  value={suggestions.find(s => s.value === newParamValue) || newParamValue}
                                  onInputChange={(_event, newValue, reason) => {
                                    if (reason === 'input') {
                                      handleNewParamValueChange(newValue || '');
                                    } else if (reason === 'clear') {
                                      setNewParamValue('');
                                    }
                                  }}
                                  onChange={(_event, newValue) => {
                                    if (typeof newValue === 'string') {
                                      handleNewParamValueChange(newValue);
                                    } else if (newValue) {
                                      handleNewParamValueChange(newValue.value);
                                    }
                                  }}
                                  renderInput={(params) => {
                                    const { inputProps, InputProps, ...textFieldParams } = params;
                                    return (
                                      <TextField
                                        {...textFieldParams}
                                        placeholder={t('shortcut.paramValuePlaceholder')}
                                        size="small"
                                        variant="outlined"
                                        type="text"
                                        slotProps={{
                                          input: {
                                            ...InputProps,
                                            startAdornment: (
                                              <>
                                                {operatorAdornment}
                                                {InputProps?.startAdornment}
                                              </>
                                            ),
                                          },
                                          htmlInput: {
                                            ...inputProps,
                                            ...(isNumeric ? { inputMode: 'numeric' as const } : {}),
                                          },
                                        }}
                                        sx={{ '& .MuiOutlinedInput-root': { fontSize: '0.875rem' } }}
                                        onKeyPress={(e) => {
                                          if (e.key === 'Enter' && newParamKey && newParamValue) {
                                            handleAddSharedParam();
                                          }
                                        }}
                                      />
                                    );
                                  }}
                                  renderOption={(props, option) => (
                                    <Box component="li" {...props}>
                                      <Typography variant="body2">
                                        {typeof option === 'string' ? option : option.label}
                                      </Typography>
                                    </Box>
                                  )}
                                  sx={{ width: '100%' }}
                                />
                              );
                            }

                            return (
                              <TextField
                                fullWidth
                                placeholder={t('shortcut.paramValuePlaceholder')}
                                value={newParamValue}
                                onChange={(e) => handleNewParamValueChange(e.target.value)}
                                size="small"
                                variant="outlined"
                                type={isNumeric ? 'number' : 'text'}
                                slotProps={{ input: { startAdornment: operatorAdornment } }}
                                sx={{ '& .MuiOutlinedInput-root': { fontSize: '0.875rem' } }}
                                onKeyPress={(e) => {
                                  if (e.key === 'Enter' && newParamKey && newParamValue) {
                                    handleAddSharedParam();
                                  }
                                }}
                              />
                            );
                          })()}
                        </TableCell>
                        <TableCell sx={{ p: 1, width: '10%', textAlign: 'center' }}>
                          <Button
                            variant="contained"
                            size="small"
                            startIcon={<AddIcon />}
                            onClick={handleAddSharedParam}
                            disabled={!newParamKey || !newParamValue}
                            sx={{ flexShrink: 0, whiteSpace: 'nowrap', minWidth: 64 }}
                          >
                            {t('shortcut.add')}
                          </Button>
                        </TableCell>
                      </TableRow>
                    </TableBody>
                  </Table>
                </TableContainer>
              </Box>

              {/* Generated URL and Script */}
              <Box sx={{ display: 'flex', flexDirection: 'column', gap: spacing.spacing }}>
                <Typography variant="subtitle2" color="text.secondary">
                  {t('shortcut.generatedUrl')}
                </Typography>
                <Paper variant="outlined" sx={{ p: spacing.spacing, bgcolor: 'action.hover', display: 'flex', alignItems: 'center', gap: spacing.spacing }}>
                  <Typography
                    component="pre"
                    variant="caption"
                    sx={{
                      flex: 1,
                      minWidth: 0,
                      m: 0,
                      fontFamily: 'monospace',
                      whiteSpace: 'pre-wrap',
                      wordBreak: 'break-all',
                      fontSize: `calc(${spacing.fontSize} - 0.05rem)`,
                      lineHeight: spacing.lineHeight,
                    }}
                  >
                    {selectedUrl || '—'}
                  </Typography>
                  <IconButton
                    size={spacing.iconSize}
                    onClick={copySelectedUrl}
                    disabled={!selectedInput}
                    aria-label={t('shortcut.copyUrl')}
                  >
                    <ContentCopyIcon fontSize={spacing.iconSize} />
                  </IconButton>
                </Paper>

                <Typography variant="subtitle2" color="text.secondary" sx={{ mt: spacing.spacing }}>
                  {t('shortcut.generatedScript')}
                </Typography>
                <Paper variant="outlined" sx={{ p: spacing.spacing, bgcolor: 'action.hover', display: 'flex', alignItems: 'center', gap: spacing.spacing }}>
                  <Typography
                    component="pre"
                    variant="caption"
                    sx={{
                      flex: 1,
                      minWidth: 0,
                      m: 0,
                      fontFamily: 'monospace',
                      whiteSpace: 'pre-wrap',
                      wordBreak: 'break-all',
                      fontSize: `calc(${spacing.fontSize} - 0.05rem)`,
                      lineHeight: spacing.lineHeight,
                    }}
                  >
                    {selectedScript || '—'}
                  </Typography>
                  <IconButton
                    size={spacing.iconSize}
                    onClick={copySelectedScript}
                    disabled={!selectedInput}
                    aria-label={t('shortcut.copyScript')}
                  >
                    <ContentCopyIcon fontSize={spacing.iconSize} />
                  </IconButton>
                </Paper>

                {selectedInput ? (
                  <ButtonGroup variant="outlined" size="small" sx={{ flexWrap: 'wrap' }}>
                    <Button
                      startIcon={<OpenInBrowserIcon />}
                      onClick={openSelectedTally}
                      disabled={isSelectedSpecial}
                    >
                      {t('shortcut.tally')}
                    </Button>
                    <Button
                      startIcon={<ContentCopyIcon />}
                      onClick={copySelectedKey}
                      disabled={isSelectedSpecial}
                    >
                      {t('shortcut.keyBtn')}
                    </Button>
                    <Button
                      startIcon={<PlayArrowIcon />}
                      color="primary"
                      onClick={trySelected}
                    >
                      {t('shortcut.try')}
                    </Button>
                  </ButtonGroup>
                ) : (
                  <Typography variant="caption" color="text.secondary">
                    {t('shortcut.selectInputHint')}
                  </Typography>
                )}
              </Box>

              {/* Batch URLs */}
              <Accordion disableGutters>
                <AccordionSummary expandIcon={<ExpandMoreIcon />}>
                  <Typography variant="subtitle2" color="text.secondary">
                    {t('shortcut.batchUrls')} ({filteredInputs.length})
                  </Typography>
                </AccordionSummary>
                <AccordionDetails sx={{ p: 0 }}>
                  <Box sx={{ height: 360 }}>
                    <VirtualizedInputList
                      width="100%"
                      height={360}
                      itemCount={filteredInputs.length}
                      itemSize={spacing.itemHeight + 8}
                      innerElementType={VirtualizedListInnerElement}
                      itemData={batchItemData}
                    >
                      {VirtualizedInputItem}
                    </VirtualizedInputList>
                  </Box>
                </AccordionDetails>
              </Accordion>
            </Box>
          </Paper>
        </Box>
      )}

      <ToastSnackbar toast={toast} onClose={hideToast} />
    </Box>
  );
};

export default ShortcutGenerator;