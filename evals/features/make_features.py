#!/usr/bin/env python3
"""Write features.json and the hidden acceptance tests for the 50-feature benchmark.

Each feature is a user request with exact widget keys, and a hidden widget
test the agent never sees. Run once after editing FEATURES:

    python3 evals/features/make_features.py
"""
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent

RULES = (
    " Keep `const CalcApp()` working (add only optional named constructor parameters). "
    "Give every new control exactly the key named here. Results show at most 10 decimal "
    "places with trailing zeros removed. Keep all existing behaviour working."
)


def d(n):
    """Dart list of key literals for the digits of n."""
    return ", ".join(f"'{'btn_dot' if c == '.' else 'btn_' + c}'" for c in n)


def press_case(name, keys, expected, pre=""):
    return f"""  testWidgets({name!r}, (t) async {{
    {pre}expect(await run(t, [{keys}]), {expected!r});
  }});
"""


F = []  # (id, prompt, dart test body)


def add(fid, prompt, body, imports=""):
    F.append({"id": fid, "prompt": prompt + RULES, "body": body, "imports": imports})


# ── arithmetic and input ────────────────────────────────────────────────
add("f01_percent", "Add a % button (key btn_percent) that divides the number on the display by 100.",
    press_case("50 %", d("50") + ", 'btn_percent'", "0.5") + press_case("200 %", d("200") + ", 'btn_percent'", "2"))
add("f02_sign", "Add a ± button (key btn_sign) that flips the sign of the number on the display.",
    press_case("5 ±", d("5") + ", 'btn_sign'", "-5") + press_case("5 ± ±", d("5") + ", 'btn_sign', 'btn_sign'", "5")
    + press_case("3 ± + 5 =", d("3") + ", 'btn_sign', 'btn_plus', " + d("5") + ", 'btn_equals'", "2"))
add("f03_backspace", "Add a ⌫ button (key btn_backspace) that deletes the last digit; deleting the only digit shows 0.",
    press_case("123 ⌫", d("123") + ", 'btn_backspace'", "12") + press_case("5 ⌫", d("5") + ", 'btn_backspace'", "0"))
add("f04_precision", "1 ÷ 3 currently displays 0.3333333333333333. Round every result to at most 10 decimal places, without trailing zeros.",
    press_case("1/3", d("1") + ", 'btn_divide', " + d("3") + ", 'btn_equals'", "0.3333333333")
    + press_case("2/4", d("2") + ", 'btn_divide', " + d("4") + ", 'btn_equals'", "0.5"))
add("f05_square", "Add an x² button (key btn_square) that squares the number on the display.",
    press_case("12²", d("12") + ", 'btn_square'", "144") + press_case("1.5²", d("1.5") + ", 'btn_square'", "2.25"))
add("f06_sqrt", "Add a √ button (key btn_sqrt) for the square root of the display; a negative number shows Error.",
    press_case("√16", d("16") + ", 'btn_sqrt'", "4") + press_case("√2", d("2") + ", 'btn_sqrt'", "1.4142135624")
    + press_case("√-9", d("9") + ", 'btn_sign', 'btn_sqrt'", "Error"), )
add("f07_reciprocal", "Add a 1/x button (key btn_reciprocal); 1/0 shows Error.",
    press_case("1/4", d("4") + ", 'btn_reciprocal'", "0.25") + press_case("1/0", d("0") + ", 'btn_reciprocal'", "Error"))
add("f08_power", "Add an xʸ operator button (key btn_power): 2 xʸ 10 = gives 1024.",
    press_case("2^10", d("2") + ", 'btn_power', " + d("10") + ", 'btn_equals'", "1024")
    + press_case("9^0.5", d("9") + ", 'btn_power', " + d("0.5") + ", 'btn_equals'", "3"))
add("f09_mod", "Add a mod operator button (key btn_mod) giving the remainder: 10 mod 3 = 1.",
    press_case("10 mod 3", d("10") + ", 'btn_mod', " + d("3") + ", 'btn_equals'", "1")
    + press_case("7.5 mod 2", d("7.5") + ", 'btn_mod', " + d("2") + ", 'btn_equals'", "1.5"))
add("f10_pi", "Add a π button (key btn_pi) that puts π on the display.",
    press_case("π", "'btn_pi'", "3.1415926536") + press_case("π×2", "'btn_pi', 'btn_multiply', " + d("2") + ", 'btn_equals'", "6.2831853072"))
add("f11_clear_entry", "Add a CE button (key btn_ce) that clears only the number being entered, keeping the pending operation.",
    press_case("12+5 CE 3=", d("12") + ", 'btn_plus', " + d("5") + ", 'btn_ce', " + d("3") + ", 'btn_equals'", "15"))
add("f12_repeat_equals", "Pressing = again repeats the last operation: 2 + 3 = = gives 8.",
    press_case("2+3==", d("2") + ", 'btn_plus', " + d("3") + ", 'btn_equals', 'btn_equals'", "8")
    + press_case("10-1===", d("10") + ", 'btn_minus', " + d("1") + ", 'btn_equals', 'btn_equals', 'btn_equals'", "7"))
add("f13_input_limit", "Limit entry to 15 digits; further digits are ignored.",
    press_case("20 ones", d("1" * 20), "1" * 15))
add("f14_double_zero", "Add a 00 button (key btn_00) that appends two zeros; on 0 it stays 0.",
    press_case("5 00", d("5") + ", 'btn_00'", "500") + press_case("00 on 0", "'btn_00'", "0"))
add("f15_expression", "Show the pending calculation above the display in a Text with key `expression`: after 12 + it shows `12 +`, after = it shows `12 + 3 =`.",
    """  testWidgets('expression line', (t) async {
    await run(t, [""" + d("12") + """, 'btn_plus']);
    expect(textOf(t, 'expression'), '12 +');
    await tapKeys(t, [""" + d("3") + """, 'btn_equals']);
    expect(textOf(t, 'expression'), '12 + 3 =');
  });
""")
# ── memory ──────────────────────────────────────────────────────────────
add("f16_memory_add", "Add M+ (key btn_mplus) to add the display to memory and MR (key btn_mr) to recall it.",
    press_case("5 M+ C MR", d("5") + ", 'btn_mplus', 'btn_clear', 'btn_mr'", "5")
    + press_case("5 M+ 3 M+ C MR", d("5") + ", 'btn_mplus', 'btn_clear', " + d("3") + ", 'btn_mplus', 'btn_clear', 'btn_mr'", "8"))
add("f17_memory_subtract", "Add M- (key btn_mminus) to subtract the display from memory.",
    press_case("5 M+ 2 M- MR", d("5") + ", 'btn_mplus', 'btn_clear', " + d("2") + ", 'btn_mminus', 'btn_clear', 'btn_mr'", "3"))
add("f18_memory_clear", "Add MC (key btn_mc) to clear memory.",
    press_case("5 M+ MC MR", d("5") + ", 'btn_mplus', 'btn_mc', 'btn_clear', 'btn_mr'", "0"))
add("f19_memory_indicator", "Show `M` in a Text with key `memory_indicator` while memory is not zero, and nothing (empty or absent) when it is.",
    """  testWidgets('memory indicator', (t) async {
    await run(t, [""" + d("5") + """, 'btn_mplus']);
    expect(textOf(t, 'memory_indicator'), 'M');
    await tapKey(t, 'btn_mc');
    final f = find.byKey(const Key('memory_indicator'));
    expect(f.evaluate().isEmpty || textOf(t, 'memory_indicator').trim().isEmpty, isTrue);
  });
""")
# ── history ─────────────────────────────────────────────────────────────
add("f20_history", "Show a history of results in a list with key `history_list`, newest first; entries read like `1 + 2 = 3` and the newest has key `history_item_0`, the next `history_item_1`, and so on.",
    """  testWidgets('history entry', (t) async {
    await run(t, [""" + d("1") + """, 'btn_plus', """ + d("2") + """, 'btn_equals']);
    expect(textOf(t, 'history_item_0'), contains('1 + 2 = 3'));
  });
""")
add("f21_history_recall", "Tapping a history entry puts its result on the display.",
    """  testWidgets('tap history', (t) async {
    await run(t, [""" + d("1") + """, 'btn_plus', """ + d("2") + """, 'btn_equals', 'btn_clear']);
    await tapKey(t, 'history_item_0');
    expect(display(t), '3');
  });
""")
add("f22_history_clear", "Add a button (key btn_clear_history) that empties the history.",
    """  testWidgets('clear history', (t) async {
    await run(t, [""" + d("1") + """, 'btn_plus', """ + d("2") + """, 'btn_equals', 'btn_clear_history']);
    expect(find.byKey(const Key('history_item_0')), findsNothing);
  });
""")
add("f23_history_limit", "Keep only the 10 most recent history entries.",
    """  testWidgets('history keeps 10', (t) async {
    await boot(t);
    for (var i = 0; i < 12; i++) {
      await tapKeys(t, ['btn_1', 'btn_plus', 'btn_1', 'btn_equals', 'btn_clear']);
    }
    expect(find.byKey(const Key('history_item_9')), findsOneWidget);
    expect(find.byKey(const Key('history_item_10')), findsNothing);
  });
""")
add("f24_undo", "Add an undo button (key btn_undo) that undoes the last key press, restoring the display and the pending operation.",
    press_case("2+3= undo", d("2") + ", 'btn_plus', " + d("3") + ", 'btn_equals', 'btn_undo'", "3")
    + press_case("2+3= undo =", d("2") + ", 'btn_plus', " + d("3") + ", 'btn_equals', 'btn_undo', 'btn_equals'", "5"))
# ── settings ────────────────────────────────────────────────────────────
add("f25_settings", "Add a settings button (key btn_settings) that opens a settings screen whose Scaffold has key `settings_page`, with the usual back navigation.",
    """  testWidgets('settings opens and closes', (t) async {
    await boot(t);
    await tapKey(t, 'btn_settings');
    expect(find.byKey(const Key('settings_page')), findsOneWidget);
    await t.pageBack();
    await t.pumpAndSettle();
    expect(find.byKey(const Key('display')), findsOneWidget);
  });
""")
add("f26_dark_mode", "In settings, add a dark mode switch (key `dark_mode_switch`); when on, the whole app uses a dark theme.",
    """  testWidgets('dark mode', (t) async {
    await boot(t);
    await tapKey(t, 'btn_settings');
    await tapKey(t, 'dark_mode_switch');
    await t.pageBack();
    await t.pumpAndSettle();
    final ctx = t.element(find.byKey(const Key('display')));
    expect(Theme.of(ctx).brightness, Brightness.dark);
  });
""")
add("f27_decimals_setting", "In settings, let the user choose 2 or 10 decimal places with buttons keyed `decimals_2` and `decimals_10` (10 by default).",
    """  testWidgets('2 decimals', (t) async {
    await boot(t);
    await tapKey(t, 'btn_settings');
    await tapKey(t, 'decimals_2');
    await t.pageBack();
    await t.pumpAndSettle();
    await tapKeys(t, [""" + d("2") + """, 'btn_divide', """ + d("3") + """, 'btn_equals']);
    expect(display(t), '0.67');
  });
""")
add("f28_separators", "In settings, add a thousands-separator switch (key `separators_switch`, off by default); when on, the display groups digits: 1234567 shows as 1,234,567.",
    """  testWidgets('separators', (t) async {
    await boot(t);
    await tapKey(t, 'btn_settings');
    await tapKey(t, 'separators_switch');
    await t.pageBack();
    await t.pumpAndSettle();
    await tapKeys(t, [""" + d("1234567") + """]);
    expect(display(t), '1,234,567');
  });
""")
add("f29_persist_settings", "Persist the settings (dark mode, decimal places, separators) across app restarts using the shared_preferences package.",
    """  testWidgets('settings persist', (t) async {
    SharedPreferences.setMockInitialValues({});
    await boot(t);
    await tapKey(t, 'btn_settings');
    await tapKey(t, 'decimals_2');
    await t.pageBack();
    await t.pumpAndSettle();
    await t.pumpWidget(const SizedBox());
    await boot(t);
    await tapKeys(t, [""" + d("1") + """, 'btn_divide', """ + d("3") + """, 'btn_equals']);
    expect(display(t), '0.33');
  });
""", imports="import 'package:shared_preferences/shared_preferences.dart';\n")
add("f30_long_press_clear", "Long-pressing C (btn_clear) clears memory and history as well as the display.",
    """  testWidgets('long press clear', (t) async {
    await run(t, [""" + d("5") + """, 'btn_mplus', 'btn_plus', """ + d("1") + """, 'btn_equals']);
    await tapKey(t, 'btn_clear', long: true);
    expect(find.byKey(const Key('history_item_0')), findsNothing);
    await tapKey(t, 'btn_mr');
    expect(display(t), '0');
  });
""")
# ── scientific ──────────────────────────────────────────────────────────
add("f31_scientific_mode", "Add a scientific mode toggle (key btn_scientific) that shows extra function buttons; they are hidden until it is on. The first one is sin (key btn_sin).",
    """  testWidgets('scientific toggle', (t) async {
    await boot(t);
    expect(find.byKey(const Key('btn_sin')), findsNothing);
    await tapKey(t, 'btn_scientific');
    expect(find.byKey(const Key('btn_sin')), findsOneWidget);
  });
""")
SCI = "'btn_scientific', "
add("f32_sin", "In scientific mode, sin (key btn_sin) takes degrees: sin 30 is 0.5.",
    press_case("sin 30", SCI + d("30") + ", 'btn_sin'", "0.5") + press_case("sin 90", SCI + d("90") + ", 'btn_sin'", "1"))
add("f33_cos", "Add cos (key btn_cos) in scientific mode, in degrees.",
    press_case("cos 60", SCI + d("60") + ", 'btn_cos'", "0.5") + press_case("cos 0", SCI + d("0") + ", 'btn_cos'", "1"))
add("f34_tan", "Add tan (key btn_tan) in scientific mode, in degrees; tan 90 shows Error.",
    press_case("tan 45", SCI + d("45") + ", 'btn_tan'", "1") + press_case("tan 90", SCI + d("90") + ", 'btn_tan'", "Error"))
add("f35_log", "Add log₁₀ (key btn_log) in scientific mode; log 0 shows Error.",
    press_case("log 100", SCI + d("100") + ", 'btn_log'", "2") + press_case("log 0", SCI + d("0") + ", 'btn_log'", "Error"))
add("f36_ln", "Add natural log (key btn_ln) in scientific mode; ln of 0 or a negative number shows Error.",
    press_case("ln 1", SCI + d("1") + ", 'btn_ln'", "0") + press_case("ln 0", SCI + d("0") + ", 'btn_ln'", "Error"))
add("f37_factorial", "Add n! (key btn_fact) in scientific mode for whole numbers 0 to 170; anything else shows Error.",
    press_case("5!", SCI + d("5") + ", 'btn_fact'", "120") + press_case("0!", SCI + d("0") + ", 'btn_fact'", "1")
    + press_case("3.5!", SCI + d("3.5") + ", 'btn_fact'", "Error"))
# ── keyboard and clipboard ──────────────────────────────────────────────
add("f38_keyboard", "Support a hardware keyboard: digits, + - * / (main row and numpad) and Enter for =.",
    """  testWidgets('numpad 1+2 enter', (t) async {
    await boot(t);
    for (final k in [LogicalKeyboardKey.numpad1, LogicalKeyboardKey.numpadAdd, LogicalKeyboardKey.numpad2, LogicalKeyboardKey.enter]) {
      await t.sendKeyEvent(k);
      await t.pumpAndSettle();
    }
    expect(display(t), '3');
  });
""", imports="import 'package:flutter/services.dart';\n")
add("f39_keyboard_edit", "On a hardware keyboard, Backspace deletes the last digit and Escape clears.",
    """  testWidgets('backspace and escape', (t) async {
    await run(t, [""" + d("123") + """]);
    await t.sendKeyEvent(LogicalKeyboardKey.backspace);
    await t.pumpAndSettle();
    expect(display(t), '12');
    await t.sendKeyEvent(LogicalKeyboardKey.escape);
    await t.pumpAndSettle();
    expect(display(t), '0');
  });
""", imports="import 'package:flutter/services.dart';\n")
CLIP = """    String? clip;
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') clip = (call.arguments as Map)['text'] as String?;
      if (call.method == 'Clipboard.getData') return {'text': clip};
      return null;
    });
"""
add("f40_copy", "Add a copy button (key btn_copy) that copies the display to the clipboard.",
    """  testWidgets('copy', (t) async {
""" + CLIP + """    await run(t, [""" + d("42") + """, 'btn_copy']);
    expect(clip, '42');
  });
""", imports="import 'package:flutter/services.dart';\n")
add("f41_paste", "Add a paste button (key btn_paste) that puts a number from the clipboard on the display; anything that isn't a number is ignored.",
    """  testWidgets('paste', (t) async {
""" + CLIP + """    clip = '42.5';
    expect(await run(t, ['btn_paste']), '42.5');
    clip = 'abc';
    await tapKey(t, 'btn_paste');
    expect(display(t), '42.5');
  });
""", imports="import 'package:flutter/services.dart';\n")
# ── network ─────────────────────────────────────────────────────────────
NET = (" Put the network code behind `abstract class RatesService { Future<Map<String, double>> fetchRates(); }` "
       "in lib/rates_service.dart, with `HttpRatesService` fetching JSON like {\"EUR\": 0.9} from "
       "http://127.0.0.1:8765/rates.json, and accept an optional `ratesService` in `CalcApp`.")
FAKE = """class FakeRates implements RatesService {
  FakeRates(this.rates, {this.fail = false});
  final Map<String, double> rates;
  bool fail;
  int calls = 0;
  @override
  Future<Map<String, double>> fetchRates() async {
    calls++;
    if (fail) throw Exception('offline');
    return rates;
  }
}
"""
add("f42_currency", "Add a currency converter: a button (key btn_convert) opens a screen (key `converter_page`) that shows the display's value in EUR in a Text with key `converted_EUR`." + NET,
    FAKE.replace("class", "  // ignore\n  ", 0) + """  testWidgets('convert 100 USD', (t) async {
    await boot(t, app: CalcApp(ratesService: FakeRates({'EUR': 0.9})));
    await tapKeys(t, [""" + d("100") + """, 'btn_convert']);
    expect(find.byKey(const Key('converter_page')), findsOneWidget);
    expect(textOf(t, 'converted_EUR'), contains('90'));
  });
""", imports="import 'package:falcon_calc/rates_service.dart';\n")
add("f43_offline", "When rates can't be fetched, the converter shows `Rates unavailable` (Text key `rates_error`) and a retry button (key `rates_retry`) instead of crashing.",
    """  testWidgets('offline then retry', (t) async {
    final rates = FakeRates({'EUR': 0.9}, fail: true);
    await boot(t, app: CalcApp(ratesService: rates));
    await tapKeys(t, [""" + d("100") + """, 'btn_convert']);
    expect(textOf(t, 'rates_error'), contains('Rates unavailable'));
    rates.fail = false;
    await tapKey(t, 'rates_retry');
    expect(textOf(t, 'converted_EUR'), contains('90'));
  });
""", imports="import 'package:falcon_calc/rates_service.dart';\n")
add("f44_rates_cache", "Fetch rates at most once per 10 minutes: opening the converter again reuses them.",
    """  testWidgets('rates cached', (t) async {
    final rates = FakeRates({'EUR': 0.9});
    await boot(t, app: CalcApp(ratesService: rates));
    await tapKeys(t, [""" + d("100") + """, 'btn_convert']);
    await t.pageBack();
    await t.pumpAndSettle();
    await tapKey(t, 'btn_convert');
    expect(rates.calls, 1);
  });
""", imports="import 'package:falcon_calc/rates_service.dart';\n")
# ── accessibility and layout ────────────────────────────────────────────
add("f45_semantics", "Give the operator buttons screen-reader labels: plus, minus, times, divide, equals, clear, and decimal point for the dot.",
    """  testWidgets('semantic labels', (t) async {
    final handle = t.ensureSemantics();
    await boot(t);
    for (final label in ['plus', 'minus', 'times', 'divide', 'equals', 'clear', 'decimal point']) {
      expect(find.bySemanticsLabel(RegExp('^' + label + r'$', caseSensitive: false)), findsWidgets, reason: label);
    }
    handle.dispose();
  });
""")
add("f46_cube_root", "Add a cube root button (key btn_cbrt) in scientific mode; it works for negative numbers too.",
    press_case("∛27", SCI + d("27") + ", 'btn_cbrt'", "3") + press_case("∛-8", SCI + d("8") + ", 'btn_sign', 'btn_cbrt'", "-2"))
add("f47_random", "Add a Rand button (key btn_rand) in scientific mode that puts a random number from 0 (inclusive) to 1 (exclusive) on the display.",
    """  testWidgets('random in [0, 1)', (t) async {
    await run(t, ['btn_scientific', 'btn_rand']);
    final v = double.parse(display(t));
    expect(v >= 0 && v < 1, isTrue);
  });
""")
add("f48_comma_decimal", "In settings, add a switch (key `comma_decimal_switch`, off by default) that uses a comma as the decimal separator: 2.5 shows as 2,5.",
    """  testWidgets('comma decimal', (t) async {
    await boot(t);
    await tapKey(t, 'btn_settings');
    await tapKey(t, 'comma_decimal_switch');
    await t.pageBack();
    await t.pumpAndSettle();
    await tapKeys(t, [""" + d("2.5") + """]);
    expect(display(t), '2,5');
  });
""")
add("f49_landscape", "Support a wide landscape window (1600×800): no overflow, and in scientific mode the functions sit beside the keypad.",
    """  testWidgets('landscape', (t) async {
    t.view.physicalSize = const Size(3200, 1600);
    t.view.devicePixelRatio = 2.0;
    addTearDown(t.view.reset);
    await t.pumpWidget(const CalcApp());
    await t.pumpAndSettle();
    await tapKey(t, 'btn_scientific');
    expect(t.takeException(), isNull);
    expect(find.byKey(const Key('btn_sin')).hitTestable(), findsOneWidget);
  });
""")
add("f50_e", "Add an e button (key btn_e) in scientific mode that puts Euler's number on the display.",
    press_case("e", SCI + "'btn_e'", "2.7182818285"))

assert len(F) == 50, len(F)

# Measured after every feature, not a feature: does the app still meet
# Flutter's accessibility guidelines and survive 200% text?
A11Y = """import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import '_h.dart';

void main() {
  testWidgets('a11y: text contrast', (t) async {
    final h = t.ensureSemantics();
    await boot(t);
    await expectLater(t, meetsGuideline(textContrastGuideline));
    h.dispose();
  });
  testWidgets('a11y: android tap targets', (t) async {
    final h = t.ensureSemantics();
    await boot(t);
    await expectLater(t, meetsGuideline(androidTapTargetGuideline));
    h.dispose();
  });
  testWidgets('a11y: ios tap targets', (t) async {
    final h = t.ensureSemantics();
    await boot(t);
    await expectLater(t, meetsGuideline(iOSTapTargetGuideline));
    h.dispose();
  });
  testWidgets('a11y: labelled tap targets', (t) async {
    final h = t.ensureSemantics();
    await boot(t);
    await expectLater(t, meetsGuideline(labeledTapTargetGuideline));
    h.dispose();
  });
  testWidgets('a11y: 200% text, no overflow', (t) async {
    t.platformDispatcher.textScaleFactorTestValue = 2.0;
    addTearDown(t.platformDispatcher.clearTextScaleFactorTestValue);
    await boot(t);
    expect(t.takeException(), isNull);
  });
}
"""


def main():
    hidden = HERE / "hidden"
    hidden.mkdir(exist_ok=True)
    for f in F:
        fake = FAKE if "FakeRates" in f["body"] else ""
        body = f["body"].replace(FAKE.replace("class", "  // ignore\n  ", 0), "")
        test = (
            "import 'package:flutter/material.dart';\n"
            "import 'package:flutter_test/flutter_test.dart';\n"
            "import 'package:falcon_calc/main.dart';\n"
            f"{f['imports']}"
            "import '_h.dart';\n\n"
            f"{fake}\n"
            "void main() {\n"
            f"{body}"
            "}\n"
        )
        (hidden / f"{f['id']}_test.dart").write_text(test)
    (hidden / "zz_a11y_test.dart").write_text(A11Y)
    (HERE / "features.json").write_text(json.dumps(
        [{"id": f["id"], "prompt": f["prompt"], "test": f"{f['id']}_test.dart"} for f in F], indent=1))
    print(f"wrote {len(F)} features")


if __name__ == "__main__":
    main()
