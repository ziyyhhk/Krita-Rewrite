/*
 *  SPDX-FileCopyrightText: 2007 Cyrille Berger <cberger@cberger.net>
 *
 *  SPDX-License-Identifier: LGPL-2.1-or-later
 */

#ifndef _KO_SCALE_COLOR_CONVERSION_TRANSFORMATION_H_
#define _KO_SCALE_COLOR_CONVERSION_TRANSFORMATION_H_

#include <KoColorConversionTransformation.h>
#include <KoColorConversionTransformationFactory.h>

#include <cstddef>
#include <type_traits>

#ifdef KRITA_HAVE_RUST_KERNELS
// Krita-Rewrite: optional Rust kernels (libs/pigment/rust-kernels).
// When the macro is not defined these declarations are absent and the
// original scalar loop below is used unchanged.
extern "C" {
void krita_px_f32_to_u8(const float *src, quint8 *dst, std::size_t n);
void krita_px_f32_to_u16(const float *src, quint16 *dst, std::size_t n);
}
#endif
/**
 * This transformation allows to convert between two color spaces with the same
 * color model but different channel type.
 */
template<typename _src_CSTraits_, typename _dst_CSTraits_>
class KoScaleColorConversionTransformation : public KoColorConversionTransformation
{
public:
    KoScaleColorConversionTransformation(const KoColorSpace* srcCs, const KoColorSpace* dstCs) : KoColorConversionTransformation(srcCs, dstCs) {
        Q_ASSERT(srcCs->colorModelId() == dstCs->colorModelId());
    }
    virtual void transform(const quint8 *srcU8, quint8 *dstU8, qint32 nPixels) const {
        const typename _src_CSTraits_::channels_type* src = _src_CSTraits_::nativeArray(srcU8);
        typename _dst_CSTraits_::channels_type* dst = _dst_CSTraits_::nativeArray(dstU8);
#ifdef KRITA_HAVE_RUST_KERNELS
        if constexpr (std::is_same_v<typename _src_CSTraits_::channels_type, float> &&
                      std::is_same_v<typename _dst_CSTraits_::channels_type, quint8>) {
            if (nPixels > 0) {
                krita_px_f32_to_u8(src, dst,
                                   static_cast<std::size_t>(_src_CSTraits_::channels_nb) *
                                       static_cast<std::size_t>(nPixels));
            }
            return;
        } else if constexpr (std::is_same_v<typename _src_CSTraits_::channels_type, float> &&
                             std::is_same_v<typename _dst_CSTraits_::channels_type, quint16>) {
            if (nPixels > 0) {
                krita_px_f32_to_u16(src, dst,
                                    static_cast<std::size_t>(_src_CSTraits_::channels_nb) *
                                        static_cast<std::size_t>(nPixels));
            }
            return;
        }
#endif
        for (quint32 i = 0; i < _src_CSTraits_::channels_nb * nPixels; i++) {
            dst[i] = KoColorSpaceMaths<typename _src_CSTraits_::channels_type, typename _dst_CSTraits_::channels_type>::scaleToA(src[i]);
        }
    }
};

/**
 * Factory to create KoScaleColorConversionTransformation.
 */
template<typename _src_CSTraits_, typename _dst_CSTraits_>
class KoScaleColorConversionTransformationFactory : public KoColorConversionTransformationFactory
{
public:
    KoScaleColorConversionTransformationFactory(const QString& _colorModelId, const QString& _profileName, const QString& _srcDepthId, const QString& _dstDepthId)
            : KoColorConversionTransformationFactory(_colorModelId,  _srcDepthId, _profileName, _colorModelId, _dstDepthId, _profileName),
            hdr(((srcColorDepthId() == Float16BitsColorDepthID.id()) &&
                 (dstColorDepthId() == Float32BitsColorDepthID.id())) ||
                ((srcColorDepthId() == Float32BitsColorDepthID.id()) &&
                 (dstColorDepthId() == Float16BitsColorDepthID.id()))) {
    }
    virtual KoColorConversionTransformation* createColorTransformation(const KoColorSpace* srcColorSpace, const KoColorSpace* dstColorSpace, KoColorConversionTransformation::Intent renderingIntent = KoColorConversionTransformation::internalRenderingIntent()) const {
        Q_UNUSED(renderingIntent);
        Q_ASSERT(canBeSource(srcColorSpace));
        Q_ASSERT(canBeDestination(dstColorSpace));
        return new KoScaleColorConversionTransformation<_src_CSTraits_, _dst_CSTraits_>(srcColorSpace, dstColorSpace);
    }
    virtual bool conserveColorInformation() const {
        return true;
    }
    virtual bool conserveDynamicRange() const {
        return hdr;
    }
private:
    bool hdr;
};

#endif
