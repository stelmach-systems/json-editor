# Schematy lokalne

Źródłem plików jest [SchemaStore](https://github.com/SchemaStore/schemastore/tree/master/src/schemas/json) na licencji [Apache 2.0](LICENSE).
Pobrano pliki package.json, tsconfig.json, babelrc.json i eslintrc.json.
Plik package.json ma tu nazwę package.schema.json, aby narzędzia Node nie traktowały go jako manifestu pakietu.
Funkcja local_schema w tools.rs usuwa odwołania do zewnętrznych schematów z kopii w pamięci. Dotyczy to opcji dodatkowych narzędzi w package.json i wtyczek w eslintrc.json.


Plik `catalog.json` powstał 16 grudnia 2026 r. z [katalogu SchemaStore](https://github.com/SchemaStore/schemastore/blob/master/src/api/json/catalog.json) na tej samej licencji. Zawiera 1664 pozycje z adresem HTTPS. Każda pozycja jest tablicą obejmującą nazwę, URL i wzorce nazw plików. Indeks jest wbudowany w aplikację, a treść wybranego schematu jest pobierana na żądanie. Warunki użycia zewnętrznych schematów określają ich autorzy.
