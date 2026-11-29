// Synthetic globals.h for spec-extractor tests.
static EnumName_t<wchar_t *, FrameAnalysisOptions> FrameAnalysisOptionNames[] = {
	{L"dump_rt", FrameAnalysisOptions::DUMP_RT},
	{L"jpg", FrameAnalysisOptions::FMT_2D_JPS},
	{L"buf", FrameAnalysisOptions::FMT_BUF_BIN},
	{L"txt", FrameAnalysisOptions::FMT_BUF_TXT},
	{NULL, FrameAnalysisOptions::INVALID} // End of list marker
};
