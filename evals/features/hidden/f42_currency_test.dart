import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import 'package:falcon_calc/rates_service.dart';
import '_h.dart';

class FakeRates implements RatesService {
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

void main() {
  testWidgets('convert 100 USD', (t) async {
    await boot(t, app: CalcApp(ratesService: FakeRates({'EUR': 0.9})));
    await tapKeys(t, ['btn_1', 'btn_0', 'btn_0', 'btn_convert']);
    expect(find.byKey(const Key('converter_page')), findsOneWidget);
    expect(textOf(t, 'converted_EUR'), contains('90'));
  });
}
