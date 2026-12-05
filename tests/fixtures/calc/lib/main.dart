import 'package:flutter/material.dart';

void main() => runApp(const CalcApp());

class CalcApp extends StatelessWidget {
  const CalcApp({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Falcon Calc',
      theme: ThemeData(colorSchemeSeed: Colors.indigo, useMaterial3: true),
      home: const CalculatorPage(),
    );
  }
}

class CalculatorPage extends StatefulWidget {
  const CalculatorPage({super.key});

  @override
  State<CalculatorPage> createState() => _CalculatorPageState();
}

class _CalculatorPageState extends State<CalculatorPage> {
  static const double _maxExactInt = 1e15;
  static const double _buttonFontSize = 26;
  static const double _displayFontSize = 56;

  // Only the display text is rendered, so it lives in a notifier and the
  // keypad is never rebuilt when it changes.
  final ValueNotifier<String> _displayText = ValueNotifier('0');
  double? _accumulator;
  String? _pendingOp;
  bool _startNew = true;

  String get _display => _displayText.value;
  set _display(String text) => _displayText.value = text;

  @override
  void dispose() {
    _displayText.dispose();
    super.dispose();
  }

  static String _format(double v) {
    if (v == v.truncateToDouble() && v.abs() < _maxExactInt) {
      return v.toInt().toString();
    }

    return v.toString();
  }

  void _onDigit(String digit) {
    if (_startNew || _display == '0' || _display == 'Error') {
      _display = digit;
      _startNew = false;
    } else {
      _display += digit;
    }
  }

  void _onDecimal() {
    if (_startNew || _display == 'Error') {
      _display = '0.';
      _startNew = false;
    } else if (!_display.contains('.')) {
      _display += '.';
    }
  }

  double? _apply(double a, double b, String symbol) {
    switch (symbol) {
      case '+':
        return a + b;
      case '−':
        return a - b;
      case '×':
        return a * b;
      case '÷':
        return b == 0 ? null : a / b;
    }

    return b;
  }

  void _evaluate() {
    final current = double.tryParse(_display);
    if (_accumulator != null && _pendingOp != null && current != null) {
      final result = _apply(_accumulator!, current, _pendingOp!);
      _display = result == null ? 'Error' : _format(result);
      _accumulator = result;
    } else {
      _accumulator = current;
    }
  }

  void _onOperator(String symbol) {
    if (_display == 'Error') return;
    if (!_startNew) {
      _evaluate();
    } else {
      _accumulator ??= double.tryParse(_display);
    }
    _pendingOp = _display == 'Error' ? null : symbol;
    _startNew = true;
  }

  void _onEquals() {
    if (_pendingOp == null || _display == 'Error') return;
    _evaluate();
    _pendingOp = null;
    _accumulator = null;
    _startNew = true;
  }

  void _onClear() {
    _display = '0';
    _accumulator = null;
    _pendingOp = null;
    _startNew = true;
  }

  Widget _button(String label, String key, VoidCallback onTap, {Color? color}) {
    return Expanded(
      child: Padding(
        padding: const EdgeInsets.all(6),
        child: FilledButton.tonal(
          key: Key(key),
          style: FilledButton.styleFrom(
            backgroundColor: color,
            minimumSize: const Size.fromHeight(64),
            shape: const RoundedRectangleBorder(
              borderRadius: BorderRadius.all(Radius.circular(16)),
            ),
          ),
          onPressed: onTap,
          child: Text(label, style: const TextStyle(fontSize: _buttonFontSize)),
        ),
      ),
    );
  }

  Widget _digit(String digit) =>
      _button(digit, 'btn_$digit', () => _onDigit(digit));

  Widget _op(String label, String key) {
    final opColor = Theme.of(context).colorScheme.primaryContainer;

    return _button(label, key, () => _onOperator(label), color: opColor);
  }

  Widget _displayPanel() {
    return Expanded(
      child: Container(
        alignment: Alignment.bottomRight,
        padding: const EdgeInsets.all(24),
        child: ValueListenableBuilder<String>(
          valueListenable: _displayText,
          builder: (context, text, _) => Text(
            text,
            key: const Key('display'),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(
              fontSize: _displayFontSize,
              fontWeight: FontWeight.w300,
            ),
          ),
        ),
      ),
    );
  }

  List<Widget> _keypadRows() {
    final scheme = Theme.of(context).colorScheme;

    return [
      Row(
        children: [
          _button('C', 'btn_clear', _onClear, color: scheme.errorContainer),
          _op('÷', 'btn_divide'),
        ],
      ),
      Row(
        children: [
          _digit('7'),
          _digit('8'),
          _digit('9'),
          _op('×', 'btn_multiply'),
        ],
      ),
      Row(
        children: [
          _digit('4'),
          _digit('5'),
          _digit('6'),
          _op('−', 'btn_minus'),
        ],
      ),
      Row(
        children: [_digit('1'), _digit('2'), _digit('3'), _op('+', 'btn_plus')],
      ),
      Row(
        children: [
          _digit('0'),
          _button('.', 'btn_dot', _onDecimal),
          _button(
            '=',
            'btn_equals',
            _onEquals,
            color: scheme.tertiaryContainer,
          ),
        ],
      ),
    ];
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Falcon Calc')),
      body: SafeArea(
        child: Column(
          children: [
            _displayPanel(),
            ..._keypadRows(),
            const SizedBox(height: 8),
          ],
        ),
      ),
    );
  }
}
