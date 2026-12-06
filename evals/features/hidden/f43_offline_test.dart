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
  testWidgets('offline then retry', (t) async {
    final rates = FakeRates({'EUR': 0.9}, fail: true);
    await boot(t, app: CalcApp(ratesService: rates));
    await tapKeys(t, ['btn_1', 'btn_0', 'btn_0', 'btn_convert']);
    expect(textOf(t, 'rates_error'), contains('Rates unavailable'));
    rates.fail = false;
    await tapKey(t, 'rates_retry');
    expect(textOf(t, 'converted_EUR'), contains('90'));
  });
}
