# laravel-mobile-pass

Boletos y pases para Apple Wallet y Google Wallet: generarlos, entregarlos y actualizarlos cuando cambia el evento. Es el equivalente de `spatie/laravel-mobile-pass` (287 mil instalaciones; última versión 1.12.1, del 30 de noviembre de 2026). Va en `crates/mobile-pass/`, con el nombre de crate `laravel-mobile-pass`, libre al 7 de diciembre de 2026.

Es el paquete que Venís necesita para el wallet de boletos de los invitados.

## Riesgo

El paquete original es de Spatie, que ya portó 27 paquetes a Laravel Rust y sigue sacando más. Antes de empezar, y antes de publicar, revisa que no exista `spatie-laravel-mobile-pass` en crates.io ni un repo de Rust en `github.com/spatie`.

## API a replicar

Saca la API exacta del README y del código de `spatie/laravel-mobile-pass` antes de diseñar: los tipos de pase que soporta (boletos de evento, abordaje, cupones, membresías, tarjetas de regalo), cómo se construye un pase, cómo se guarda y cómo se manda una actualización. Mantén los mismos nombres de conceptos para que quien viene de PHP lo reconozca.

## Apple Wallet

Un pase de Apple es un `.pkpass`: un zip con `pass.json`, las imágenes (`icon.png`, `logo.png`, con sus variantes `@2x`), un `manifest.json` con el SHA-1 de cada archivo y una `signature`. La firma es PKCS#7 desprendida del manifest, hecha con el certificado del Pass Type ID y el certificado intermedio WWDR de Apple. Se entrega con `content-type: application/vnd.apple.pkpass`.

- **Para construirlo:** ya existen crates que arman y firman `.pkpass`: `pkpass`, `passes` y `wallet-pass`. Evalúa cuál está mantenido y si firma sin OpenSSL. Si ninguno sirve, la firma se puede hacer con el crate `cms` de RustCrypto.
- **Actualizaciones:** Apple llama a un web service del servidor (indicado en `webServiceURL` del pase) para registrar dispositivos y pedir la versión nueva. Hay que implementar esas rutas con prefijo `/mobile-pass/...`, una tabla de registros de dispositivos y una notificación push vacía por APNs con el certificado del pase. Para el push puedes apoyarte en `laravel-apn`, que ya existe.
- **Configuración:** `MOBILE_PASS_APPLE_TEAM_ID`, `MOBILE_PASS_APPLE_PASS_TYPE_ID`, `MOBILE_PASS_APPLE_CERTIFICATE` (ruta o contenido) y su contraseña, y `MOBILE_PASS_APPLE_WWDR_CERTIFICATE`.

## Google Wallet

En Google no hay archivo: se crea una clase (el evento) y un objeto (el boleto de cada invitado) con la API REST de Google Wallet, usando una cuenta de servicio. El invitado lo guarda con un enlace "Agregar a Google Wallet", que lleva un JWT firmado con la llave de la cuenta de servicio. Para actualizar un boleto, se modifica el objeto con la API.

- **Para construirlo:** el cliente HTTP de Laravel Rust para la API, y el crate `jsonwebtoken` (RS256) para el JWT.
- **Configuración:** `MOBILE_PASS_GOOGLE_ISSUER_ID` y `MOBILE_PASS_GOOGLE_SERVICE_ACCOUNT` (ruta o contenido del JSON).

Confirma los detalles del flujo actual en la documentación de Google Wallet para desarrolladores antes de implementarlo.

## Alcance de la 0.1

1. Boletos de evento (event tickets) en los dos wallets, con nombre del evento, fecha, lugar, nombre del invitado y un QR con el código del boleto.
2. Descarga del `.pkpass` y enlace a Google Wallet desde un handler.
3. Una migración `mobile_pass_passes` para guardar los pases emitidos y poder actualizarlos.
4. Actualización: cambiar un campo (por ejemplo, la hora del evento) y mandarlo a todos los boletos emitidos, en Apple y en Google.

Los demás tipos de pase quedan para la 0.2.

## Tests

1. El `.pkpass` es un zip con `pass.json`, `manifest.json` y `signature`, y el SHA-1 del manifest coincide con cada archivo.
2. La firma se verifica con el certificado de prueba (genera un certificado autofirmado para los tests, nunca uses el real).
3. El JWT de Google se decodifica con la llave pública de prueba y trae la clase y el objeto.
4. Las rutas del web service de Apple registran y borran un dispositivo, y devuelven el pase actualizado.
5. Una actualización manda un push por cada dispositivo registrado (con un fake de APNs) y un PATCH a Google (con un fake del cliente HTTP).

## Prueba manual obligatoria

Antes de publicar, agrega un boleto real a un iPhone y a un Android, cambia la hora del evento y confirma que el boleto se actualiza en los dos.
