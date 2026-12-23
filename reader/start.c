// The program around libCADReader.dylib, which is shared by several of them.
int cad_reader_main(int argc, char **argv);
int main(int argc, char **argv) { return cad_reader_main(argc, argv); }
