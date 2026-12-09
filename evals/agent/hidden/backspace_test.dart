import 'package:flutter_test/flutter_test.dart';
import '_helpers.dart';

void main() {
  testWidgets('⌫ deletes the last digit', (t) async {
    expect(await press(t, ['btn_1', 'btn_2', 'btn_3', 'btn_backspace']), '12');
  });
  testWidgets('deleting the only digit shows 0', (t) async {
    expect(await press(t, ['btn_5', 'btn_backspace']), '0');
  });
}
