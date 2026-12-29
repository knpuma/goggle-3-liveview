using System.Runtime.InteropServices;

namespace Goggles3.Core;

// Windows SDK interfaces in mfidl.h, mfreadwrite.h and mfobjects.h.
internal static partial class MediaFoundation
{
    internal static readonly Guid SourceType = new("c60ac5fe-252a-478f-a0ef-bc8fa5f7cad3");
    internal static readonly Guid VideoCapture = new("8ac3587a-4ae7-42d8-99e0-0a6013eef90f");
    internal static readonly Guid FriendlyName = new("60d0e559-52f8-4fa2-bbce-acdb34a8ec01");
    internal static readonly Guid SymbolicLink = new("58f0aad8-22bf-4f8a-bb3d-d2c4978c6e2f");
    internal static readonly Guid AdvancedProcessing = new("0f81da2c-b537-4672-a8b2-a681b17307a3");
    internal static readonly Guid LowLatency = new("9c27891a-ed7a-40e1-88e8-b22727a024ee");
    internal static readonly Guid Rgb32 = new("00000016-0000-0010-8000-00aa00389b71");
    internal static readonly Guid Mjpeg = new("47504a4d-0000-0010-8000-00aa00389b71");

    [DllImport("mf.dll", PreserveSig = false)]
    internal static extern void MFEnumDeviceSources(IMFAttributes attributes, out nint items, out int count);
    [DllImport("mf.dll", PreserveSig = false)]
    internal static extern void MFCreateDeviceSource(IMFAttributes attributes, out IMFMediaSource source);
    [DllImport("mfreadwrite.dll", PreserveSig = false)]
    internal static extern void MFCreateSourceReaderFromMediaSource(IMFMediaSource source, IMFAttributes attributes,
        out IMFSourceReader reader);

    [ComImport, Guid("279a808d-aec7-40c8-9c6b-a6b492c78a66"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IMFMediaSource
    {
        void GetEvent(); void BeginGetEvent(); void EndGetEvent(); void QueueEvent();
        void GetCharacteristics(); void CreatePresentationDescriptor(); void Start(); void Stop(); void Pause();
        [PreserveSig] int Shutdown();
    }

    [ComImport, Guid("70ae66f2-c809-4e4f-8915-bdcb406b7993"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IMFSourceReader
    {
        void GetStreamSelection();
        void SetStreamSelection(int stream, [MarshalAs(UnmanagedType.Bool)] bool selected);
        [PreserveSig] int GetNativeMediaType(int stream, int index, out IMFMediaType type);
        void GetCurrentMediaType(int stream, out IMFMediaType type);
        void SetCurrentMediaType(int stream, nint reserved, IMFMediaType type);
        void SetCurrentPosition();
        void ReadSample(int stream, int flags, out int actualStream, out int streamFlags,
            out long timestamp, out IMFSample? sample);
    }

    [ComImport, Guid("33ae5ea6-4316-436f-8ddd-d73d22f829ec"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IMF2DBuffer2
    {
        void Lock2D(); void Unlock2D(); void GetScanline0AndPitch(); void IsContiguousFormat();
        void GetContiguousLength(); void ContiguousCopyTo(); void ContiguousCopyFrom();
        void Lock2DSize(int flags, out nint firstRow, out int pitch, out nint start, out int length);
    }
}
